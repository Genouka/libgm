// SPDX-License-Identifier: GPL-3.0-only
//! Bytecode code generator: AST → Vec<Instruction>.

use std::collections::HashMap;

use libgm::gml::instruction::CodeVariable;
use libgm::gml::instruction::ComparisonType;
use libgm::gml::instruction::DataType;
use libgm::gml::instruction::InstanceType;
use libgm::gml::instruction::Instruction;
use libgm::gml::instruction::PushValue;
use libgm::gml::instruction::VariableType;
use libgm::prelude::*;
use libgm::wad::elem::function::Function;
use libgm::wad::elem::variable::Variable;

use crate::ast::*;
use crate::parser;

/// A label for branch backpatching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Label(u32);

/// A patch site that needs to be resolved.
#[derive(Debug)]
struct PatchSite {
    /// The instruction index that contains the branch.
    instr_index: usize,
    /// The label this branch should jump to.
    target_label: Label,
}

/// The code generator context.
pub struct CodegenContext<'a> {
    gm_data: &'a mut GMData,
    instructions: Vec<Instruction>,
    local_vars: HashMap<String, GMRef<Variable>>,
    global_vars: HashMap<String, GMRef<Variable>>,
    code_name: String,
    /// Next label ID.
    next_label: u32,
    /// Patch sites to resolve.
    patch_sites: Vec<PatchSite>,
    /// Label → instruction index mapping.
    label_positions: HashMap<u32, usize>,
    /// Known builtin variable names.
    builtin_vars: &'static [&'static str],
    /// Known object names and their GMRef.
    object_names: HashMap<String, GMRef<libgm::wad::elem::game_object::GameObject>>,
}

impl<'a> CodegenContext<'a> {
    pub fn new(gm_data: &'a mut GMData, code_name: &str) -> Self {
        // Build object name lookup
        let object_names: HashMap<String, GMRef<libgm::wad::elem::game_object::GameObject>> =
            gm_data
                .game_objects
                .element_refs()
                .filter_map(|(gm_ref, obj)| {
                    let name = obj.name(&gm_data.strings).ok()?;
                    Some((name.to_string(), gm_ref))
                })
                .collect();

        Self {
            gm_data,
            instructions: Vec::new(),
            local_vars: HashMap::new(),
            global_vars: HashMap::new(),
            code_name: code_name.to_string(),
            next_label: 0,
            patch_sites: Vec::new(),
            label_positions: HashMap::new(),
            builtin_vars: &BUILTIN_VARS,
            object_names,
        }
    }

    /// Compile a GML source string into a Vec<Instruction>.
    pub fn compile(mut self, source: &str) -> Result<Vec<Instruction>> {
        let program = parser::parse(source).map_err(|e| {
            format!(
                "Parsing GML for code entry {}: {}",
                self.code_name, e
            )
        })?;

        for stmt in &program.stmts {
            self.gen_stmt(stmt)?;
        }

        // Always end with exit if not already terminated
        if !self.instructions.is_empty() {
            let last = &self.instructions[self.instructions.len() - 1];
            if !matches!(last, Instruction::Return | Instruction::Exit) {
                self.emit(Instruction::Exit);
            }
        } else {
            self.emit(Instruction::Exit);
        }

        // Backpatch all branch offsets
        self.backpatch()?;

        Ok(self.instructions)
    }

    // ===== Label management =====

    fn create_label(&mut self) -> Label {
        let label = Label(self.next_label);
        self.next_label += 1;
        label
    }

    fn place_label(&mut self, label: Label) {
        self.label_positions.insert(label.0, self.instructions.len());
    }

    fn emit_branch(&mut self, instr: Instruction, target_label: Label) {
        let instr_index = self.instructions.len();
        self.patch_sites.push(PatchSite {
            instr_index,
            target_label,
        });
        // Placeholder offset of 0
        self.instructions.push(instr);
    }

    // ===== Instruction emission =====

    fn emit(&mut self, instr: Instruction) {
        self.instructions.push(instr);
    }

    /// Calculate the byte offset (in 4-byte words) from one instruction index to another.
    fn offset_words_between(&self, from: usize, to: usize) -> i32 {
        let mut offset: i32 = 0;
        let range = if from < to {
            from..to
        } else {
            to..from
        };
        for i in range {
            let size4 = self.instructions[i].size4();
            offset += size4 as i32;
        }
        if from < to {
            offset
        } else {
            -offset
        }
    }

    fn backpatch(&mut self) -> Result<()> {
        for site in &self.patch_sites {
            let target_pos = self
                .label_positions
                .get(&site.target_label.0)
                .ok_or_else(|| {
                    format!(
                        "Label {} not resolved during backpatch in {}",
                        site.target_label.0, self.code_name
                    )
                })?;

            let offset = self.offset_words_between(site.instr_index, *target_pos);

            // Set the jump offset on the instruction
            let instr = &mut self.instructions[site.instr_index];
            match instr {
                Instruction::Branch { jump_offset } => *jump_offset = offset,
                Instruction::BranchIf { jump_offset } => *jump_offset = offset,
                Instruction::BranchUnless { jump_offset } => *jump_offset = offset,
                Instruction::PushWithContext { jump_offset } => *jump_offset = offset,
                Instruction::PopWithContext { jump_offset } => *jump_offset = offset,
                _ => {}
            }
        }
        Ok(())
    }

    // ===== Statement codegen =====

    fn gen_stmt(&mut self, stmt: &Stmt) -> Result<()> {
        match stmt {
            Stmt::VarDecl { names } => {
                for (name, init) in names {
                    self.declare_local_var(name);
                    if let Some(init_expr) = init {
                        let target = Expr::Variable { name: name.clone() };
                        self.gen_assign(&target, AssignOp::Assign, init_expr)?;
                    }
                }
            }
            Stmt::GlobalvarDecl { names } => {
                for name in names {
                    self.get_or_create_global_var(name);
                }
            }
            Stmt::Assign { target, op, value } => {
                self.gen_assign(target, *op, value)?;
            }
            Stmt::ExprStmt { expr } => {
                self.gen_expr(expr)?;
                // Discard the result
                self.emit(Instruction::PopDiscard {
                    data_type: DataType::Variable,
                });
            }
            Stmt::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let else_label = self.create_label();
                let end_label = self.create_label();

                self.gen_expr(cond)?;
                self.emit_branch(
                    Instruction::BranchUnless { jump_offset: 0 },
                    else_label,
                );

                self.gen_stmt(then_branch)?;
                if else_branch.is_some() {
                    self.emit_branch(Instruction::Branch { jump_offset: 0 }, end_label);
                }

                self.place_label(else_label);
                if let Some(else_br) = else_branch {
                    self.gen_stmt(else_br)?;
                }

                self.place_label(end_label);
            }
            Stmt::While { cond, body } => {
                let loop_label = self.create_label();
                let end_label = self.create_label();

                self.place_label(loop_label);
                self.gen_expr(cond)?;
                self.emit_branch(
                    Instruction::BranchUnless { jump_offset: 0 },
                    end_label,
                );
                self.gen_stmt(body)?;
                self.emit_branch(Instruction::Branch { jump_offset: 0 }, loop_label);
                self.place_label(end_label);
            }
            Stmt::For {
                init,
                cond,
                update,
                body,
            } => {
                if let Some(init) = init {
                    self.gen_stmt(init)?;
                }
                let loop_label = self.create_label();
                let end_label = self.create_label();

                self.place_label(loop_label);
                if let Some(cond) = cond {
                    self.gen_expr(cond)?;
                    self.emit_branch(
                        Instruction::BranchUnless { jump_offset: 0 },
                        end_label,
                    );
                }
                self.gen_stmt(body)?;
                if let Some(update) = update {
                    self.gen_stmt(update)?;
                }
                self.emit_branch(Instruction::Branch { jump_offset: 0 }, loop_label);
                self.place_label(end_label);
            }
            Stmt::Repeat { count, body } => {
                // push count, conv.i.v, pushloc loopvar, assign, then loop with decrement
                // Simple approach: repeat(n) compiles to a while loop
                // push count → pop into a temp var, then check temp var > 0
                self.gen_expr(count)?;
                self.emit(Instruction::Convert {
                    from: DataType::Variable,
                    to: DataType::Int32,
                });
                // We'll use a loop construct: duplicate the value on stack for comparison
                // Actually, repeat(n) { body } is equivalent to:
                //   var __repeat_count = n;
                //   while (__repeat_count > 0) { body; __repeat_count--; }
                // But since we can't easily create temp vars, we'll use a simpler approach.
                // The GameMaker compiler uses: push n, conv, dup.v 1, push.i 0, cmp.v.v GT, bf end, popz.v, body, push n-1, br loop
                // Simplified: we emit a while-like loop

                let loop_label = self.create_label();
                let end_label = self.create_label();

                // Stack now has the count value as Variable
                // Store count, check > 0 each iteration
                // For simplicity: duplicate, check > 0, decrement
                self.emit(Instruction::Duplicate {
                    data_type: DataType::Variable,
                    size: 1,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Variable,
                    to: DataType::Int32,
                });
                self.emit_push_int(0);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
                self.emit(Instruction::Compare {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                    comparison_type: ComparisonType::GreaterThan,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
                self.emit_branch(
                    Instruction::BranchUnless { jump_offset: 0 },
                    end_label,
                );
                // pop the original count (we'll re-push it later minus 1)
                self.emit(Instruction::PopDiscard {
                    data_type: DataType::Variable,
                });

                self.place_label(loop_label);

                self.gen_stmt(body)?;

                // Decrement: push count - 1, then loop
                self.gen_expr(count)?;
                self.emit_push_int(1);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
                self.emit(Instruction::Subtract {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                });
                // Check > 0
                self.emit(Instruction::Duplicate {
                    data_type: DataType::Variable,
                    size: 1,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Variable,
                    to: DataType::Int32,
                });
                self.emit_push_int(0);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
                self.emit(Instruction::Compare {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                    comparison_type: ComparisonType::GreaterThan,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
                self.emit_branch(
                    Instruction::BranchIf { jump_offset: 0 },
                    loop_label,
                );
                self.emit(Instruction::PopDiscard {
                    data_type: DataType::Variable,
                });

                self.place_label(end_label);
            }
            Stmt::DoUntil { body, cond } => {
                let loop_label = self.create_label();
                let end_label = self.create_label();

                self.place_label(loop_label);
                self.gen_stmt(body)?;
                self.gen_expr(cond)?;
                self.emit(Instruction::Convert {
                    from: DataType::Variable,
                    to: DataType::Bool,
                });
                self.emit_branch(
                    Instruction::BranchUnless { jump_offset: 0 },
                    loop_label,
                );
                self.place_label(end_label);
            }
            Stmt::With { expr, body } => {
                let end_label = self.create_label();

                // Push the with expression (the instance/object)
                self.gen_expr(expr)?;
                self.emit(Instruction::Convert {
                    from: DataType::Variable,
                    to: DataType::Int32,
                });
                // pushenv
                self.emit_branch(
                    Instruction::PushWithContext { jump_offset: 0 },
                    end_label,
                );

                self.gen_stmt(body)?;

                // popenv (loops back to pushenv)
                self.emit_branch(
                    Instruction::PopWithContext { jump_offset: 0 },
                    end_label, // placeholder; popenv branches back to pushenv
                );

                self.place_label(end_label);
            }
            Stmt::Switch { expr, cases } => {
                self.gen_switch(expr, cases)?;
            }
            Stmt::Break => {
                // We'd need a break target label system; for now, emit exit as placeholder
                // TODO: proper break/continue with loop label tracking
                self.emit(Instruction::Exit);
            }
            Stmt::Continue => {
                // TODO: proper break/continue with loop label tracking
                self.emit(Instruction::Exit);
            }
            Stmt::Return { value } => {
                if let Some(expr) = value {
                    self.gen_expr(expr)?;
                    self.emit(Instruction::Convert {
                        from: DataType::Variable,
                        to: DataType::Variable,
                    });
                } else {
                    self.emit(Instruction::Convert {
                        from: DataType::Int32,
                        to: DataType::Variable,
                    });
                    self.emit_push_int(0);
                    self.emit(Instruction::Convert {
                        from: DataType::Int32,
                        to: DataType::Variable,
                    });
                }
                self.emit(Instruction::Return);
            }
            Stmt::Exit => {
                self.emit(Instruction::Exit);
            }
            Stmt::Block { stmts } => {
                for s in stmts {
                    self.gen_stmt(s)?;
                }
            }
            Stmt::Empty => {}
            Stmt::EnumDecl { name: _, members: _ } => {
                // Skip enum declarations - they don't produce bytecode
            }
            Stmt::FuncDecl { name: _, body } => {
                // Function declaration: just generate the body statements
                // The function wrapper is handled by the code entry name
                self.gen_stmt(body)?;
            }
        }
        Ok(())
    }

    fn gen_switch(&mut self, expr: &Expr, cases: &[SwitchCase]) -> Result<()> {
        let end_label = self.create_label();
        let mut case_labels = Vec::new();

        // Create a label for each case
        for _ in cases {
            case_labels.push(self.create_label());
        }

        // Evaluate the switch expression
        self.gen_expr(expr)?;

        // For each case, compare and branch
        for (i, case) in cases.iter().enumerate() {
            if let Some(value) = &case.value {
                // Duplicate the switch value for comparison
                self.emit(Instruction::Duplicate {
                    data_type: DataType::Variable,
                    size: 1,
                });
                self.gen_expr(value)?;
                self.emit(Instruction::Compare {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                    comparison_type: ComparisonType::Equal,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
                self.emit_branch(
                    Instruction::BranchIf { jump_offset: 0 },
                    case_labels[i],
                );
            }
            // Default case will just fall through
        }

        // If no case matched, jump to end (or default)
        // Find default case
        let default_idx = cases.iter().position(|c| c.value.is_none());
        if let Some(idx) = default_idx {
            self.emit_branch(
                Instruction::Branch { jump_offset: 0 },
                case_labels[idx],
            );
        } else {
            self.emit_branch(Instruction::Branch { jump_offset: 0 }, end_label);
        }

        // Emit each case body
        for (i, case) in cases.iter().enumerate() {
            self.place_label(case_labels[i]);
            // Pop the switch value for the first case that actually runs
            if i == 0 || default_idx.is_some_and(|d| d != i) {
                // Only pop if we haven't already
            }
            for stmt in &case.body {
                self.gen_stmt(stmt)?;
            }
        }

        // Pop the switch value
        self.emit(Instruction::PopDiscard {
            data_type: DataType::Variable,
        });
        self.place_label(end_label);

        Ok(())
    }

    // ===== Assignment codegen =====

    fn gen_assign(&mut self, target: &Expr, op: AssignOp, value: &Expr) -> Result<()> {
        match target {
            Expr::Variable { name } => {
                if op == AssignOp::Assign {
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    let cv = self.resolve_variable(name)?;
                    self.emit_pop_variable(&cv);
                } else {
                    // Compound assignment: dup, push value, op, pop
                    let cv = self.resolve_variable(name)?;
                    self.emit_push_variable(&cv);
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    self.emit_binary_op(op_to_binary_op(op));
                    self.emit_pop_variable(&cv);
                }
            }
            Expr::DotAccess { object, field } => {
                if op == AssignOp::Assign {
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    self.gen_expr(object)?;
                    self.emit(Instruction::Convert {
                        from: DataType::Variable,
                        to: DataType::Int32,
                    });
                    let cv = self.make_stacktop_variable(field);
                    self.emit(Instruction::Pop {
                        variable: cv,
                        type1: DataType::Variable,
                        type2: DataType::Variable,
                    });
                } else {
                    // Read current value, compute new value, store
                    self.gen_expr(object)?;
                    self.emit(Instruction::Convert {
                        from: DataType::Variable,
                        to: DataType::Int32,
                    });
                    let cv = self.make_stacktop_variable(field);
                    self.emit_push_variable(&cv);
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    self.emit_binary_op(op_to_binary_op(op));
                    // Now store: need to push object again, then pop
                    self.gen_expr(object)?;
                    self.emit(Instruction::Convert {
                        from: DataType::Variable,
                        to: DataType::Int32,
                    });
                    let cv2 = self.make_stacktop_variable(field);
                    self.emit(Instruction::Pop {
                        variable: cv2,
                        type1: DataType::Variable,
                        type2: DataType::Variable,
                    });
                }
            }
            Expr::ArrayAccess { array, index } => {
                // Check for nested array access: arr[i][j] parsed as ArrayAccess(ArrayAccess(arr, i), j)
                if let Expr::ArrayAccess { array: inner_array, index: inner_index } = array.as_ref() {
                    // This is a 2D array access: arr[i][j]
                    if op == AssignOp::Assign {
                        self.gen_expr(value)?;
                        self.emit_convert_to_var();
                        self.gen_expr(inner_index)?;
                        self.emit_convert_to_var();
                        let _cv = self.resolve_array_variable(inner_array, VariableType::MultiPush)?;
                        self.emit_push_variable(&_cv);
                        self.emit(Instruction::PushArrayContainer);
                        self.gen_expr(index)?;
                        self.emit_convert_to_var();
                        self.emit(Instruction::PopArrayFinal);
                    } else {
                        // Compound: read, compute, write
                        self.gen_expr(inner_index)?;
                        self.emit_convert_to_var();
                        let cv_read = self.resolve_array_variable(inner_array, VariableType::MultiPush)?;
                        self.emit_push_variable(&cv_read);
                        self.emit(Instruction::PushArrayContainer);
                        self.gen_expr(index)?;
                        self.emit_convert_to_var();
                        self.emit(Instruction::PushArrayFinal);
                        self.gen_expr(value)?;
                        self.emit_convert_to_var();
                        self.emit_binary_op(op_to_binary_op(op));
                        // Store
                        self.emit(Instruction::Duplicate {
                            data_type: DataType::Variable,
                            size: 1,
                        });
                        self.gen_expr(inner_index)?;
                        self.emit_convert_to_var();
                        let _cv_write = self.resolve_array_variable(inner_array, VariableType::MultiPush)?;
                        self.emit_push_variable(&_cv_write);
                        self.emit(Instruction::PushArrayContainer);
                        self.gen_expr(index)?;
                        self.emit_convert_to_var();
                        self.emit(Instruction::PopArrayFinal);
                    }
                } else if op == AssignOp::Assign {
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    self.gen_expr(index)?;
                    self.emit_convert_to_var();
                    let _cv = self.resolve_array_variable(array, VariableType::Array)?;
                    self.emit(Instruction::PopArrayFinal);
                } else {
                    // Read current: push array, push index, pushaf → value
                    self.gen_expr(index)?;
                    self.emit_convert_to_var();
                    let cv_read = self.resolve_array_variable(array, VariableType::Array)?;
                    self.emit_push_variable(&cv_read);
                    self.emit(Instruction::PushArrayFinal);
                    // Compute new value
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    self.emit_binary_op(op_to_binary_op(op));
                    // Store: push value, push index, popaf
                    self.emit(Instruction::Duplicate {
                        data_type: DataType::Variable,
                        size: 1,
                    });
                    self.gen_expr(index)?;
                    self.emit_convert_to_var();
                    let _cv_write = self.resolve_array_variable(array, VariableType::Array)?;
                    self.emit(Instruction::PopArrayFinal);
                }
            }
            Expr::DotArrayAccess {
                object,
                field,
                index,
            } => {
                if op == AssignOp::Assign {
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    self.gen_expr(object)?;
                    self.emit(Instruction::Convert {
                        from: DataType::Variable,
                        to: DataType::Int32,
                    });
                    self.gen_expr(index)?;
                    self.emit_convert_to_var();
                    let _cv = self.make_stacktop_array_variable(field);
                    self.emit(Instruction::PopArrayFinal);
                } else {
                    // Complex: read, compute, write
                    // For simplicity, just do the assign version
                    self.gen_expr(object)?;
                    self.emit(Instruction::Convert {
                        from: DataType::Variable,
                        to: DataType::Int32,
                    });
                    self.gen_expr(index)?;
                    self.emit_convert_to_var();
                    let cv_read = self.make_stacktop_array_variable(field);
                    self.emit_push_variable(&cv_read);
                    self.emit(Instruction::PushArrayFinal);
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    self.emit_binary_op(op_to_binary_op(op));
                    // Store
                    self.emit(Instruction::Duplicate {
                        data_type: DataType::Variable,
                        size: 1,
                    });
                    self.gen_expr(object)?;
                    self.emit(Instruction::Convert {
                        from: DataType::Variable,
                        to: DataType::Int32,
                    });
                    self.gen_expr(index)?;
                    self.emit_convert_to_var();
                    let _cv_write = self.make_stacktop_array_variable(field);
                    self.emit(Instruction::PopArrayFinal);
                }
            }
            Expr::Array2dAccess {
                array,
                index1,
                index2,
            } => {
                if op == AssignOp::Assign {
                    // arr[i][j] = val → push val, push i, push j, popaf
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    self.gen_expr(index1)?;
                    self.emit_convert_to_var();
                    let _cv = self.resolve_array_variable(array, VariableType::MultiPush)?;
                    self.emit_push_variable(&_cv);
                    self.emit(Instruction::PushArrayContainer);
                    self.gen_expr(index2)?;
                    self.emit_convert_to_var();
                    self.emit(Instruction::PopArrayFinal);
                } else {
                    // Compound: read, compute, write
                    self.gen_expr(index1)?;
                    self.emit_convert_to_var();
                    let cv_read = self.resolve_array_variable(array, VariableType::MultiPush)?;
                    self.emit_push_variable(&cv_read);
                    self.emit(Instruction::PushArrayContainer);
                    self.gen_expr(index2)?;
                    self.emit_convert_to_var();
                    self.emit(Instruction::PushArrayFinal);
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    self.emit_binary_op(op_to_binary_op(op));
                    // Store
                    self.emit(Instruction::Duplicate {
                        data_type: DataType::Variable,
                        size: 1,
                    });
                    self.gen_expr(index1)?;
                    self.emit_convert_to_var();
                    let _cv_write = self.resolve_array_variable(array, VariableType::MultiPush)?;
                    self.emit_push_variable(&_cv_write);
                    self.emit(Instruction::PushArrayContainer);
                    self.gen_expr(index2)?;
                    self.emit_convert_to_var();
                    self.emit(Instruction::PopArrayFinal);
                }
            }
            Expr::DsMapAccess { map, key } => {
                // map[? key] = val → ds_map_set(map, key, val)
                // For simple assign
                if op == AssignOp::Assign {
                    self.gen_expr(map)?;
                    self.emit_convert_to_var();
                    self.gen_expr(key)?;
                    self.emit_convert_to_var();
                    self.gen_expr(value)?;
                    self.emit_convert_to_var();
                    let func_ref = self.get_or_create_function("@dsMapSet");
                    self.emit(Instruction::Call {
                        function: func_ref,
                        arg_count: 3,
                    });
                    self.emit(Instruction::Convert {
                        from: DataType::Int32,
                        to: DataType::Variable,
                    });
                } else {
                    return Err(err!("Compound assignment to ds_map accessor not supported in {}", self.code_name));
                }
            }
            _ => {
                return Err(err!("Cannot assign to expression of this type in {}", self.code_name));
            }
        }
        Ok(())
    }

    // ===== Expression codegen =====

    fn gen_expr(&mut self, expr: &Expr) -> Result<()> {
        match expr {
            Expr::IntLiteral(n) => {
                self.emit_push_int(*n);
            }
            Expr::FloatLiteral(n) => {
                self.emit(Instruction::Push {
                    value: PushValue::Double(*n),
                });
                self.emit(Instruction::Convert {
                    from: DataType::Double,
                    to: DataType::Variable,
                });
            }
            Expr::StringLiteral(s) => {
                let string_ref = self.gm_data.strings.make(s);
                self.emit(Instruction::Push {
                    value: PushValue::String(string_ref),
                });
                self.emit(Instruction::Convert {
                    from: DataType::String,
                    to: DataType::Variable,
                });
            }
            Expr::True => {
                self.emit(Instruction::Push {
                    value: PushValue::Bool(true),
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
            }
            Expr::False => {
                self.emit(Instruction::Push {
                    value: PushValue::Bool(false),
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
            }
            Expr::Undefined => {
                // undefined is a builtin constant, pushed as a special value
                // In GameMaker, undefined is typically stored as a variable-type value
                self.emit_push_int(0);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
                // TODO: There should be a proper way to push undefined
            }
            Expr::Noone => {
                self.emit_push_int(-4);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
            }
            Expr::SelfId => {
                self.emit_push_int(-1);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
            }
            Expr::OtherId => {
                self.emit_push_int(-2);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
            }
            Expr::AllId => {
                self.emit_push_int(-3);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
            }
            Expr::GlobalId => {
                self.emit_push_int(-5);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
            }
            Expr::Variable { name } => {
                let cv = self.resolve_variable(name)?;
                self.emit_push_variable(&cv);
            }
            Expr::DotAccess { object, field } => {
                self.gen_expr(object)?;
                self.emit(Instruction::Convert {
                    from: DataType::Variable,
                    to: DataType::Int32,
                });
                let cv = self.make_stacktop_variable(field);
                self.emit_push_variable(&cv);
            }
            Expr::ArrayAccess { array, index } => {
                // Check for nested: arr[i][j] parsed as ArrayAccess(ArrayAccess(arr, i), j)
                if let Expr::ArrayAccess { array: inner_array, index: inner_index } = array.as_ref() {
                    self.gen_expr(inner_index)?;
                    self.emit_convert_to_var();
                    let cv = self.resolve_array_variable(inner_array, VariableType::MultiPush)?;
                    self.emit_push_variable(&cv);
                    self.emit(Instruction::PushArrayContainer);
                    self.gen_expr(index)?;
                    self.emit_convert_to_var();
                    self.emit(Instruction::PushArrayFinal);
                } else {
                    self.gen_expr(index)?;
                    self.emit_convert_to_var();
                    let cv = self.resolve_array_variable(array, VariableType::Array)?;
                    self.emit_push_variable(&cv);
                    self.emit(Instruction::PushArrayFinal);
                }
            }
            Expr::Array2dAccess {
                array,
                index1,
                index2,
            } => {
                self.gen_expr(index1)?;
                self.emit_convert_to_var();
                let cv = self.resolve_array_variable(array, VariableType::MultiPush)?;
                self.emit_push_variable(&cv);
                self.emit(Instruction::PushArrayContainer);
                self.gen_expr(index2)?;
                self.emit_convert_to_var();
                self.emit(Instruction::PushArrayFinal);
            }
            Expr::DotArrayAccess {
                object,
                field,
                index,
            } => {
                self.gen_expr(object)?;
                self.emit(Instruction::Convert {
                    from: DataType::Variable,
                    to: DataType::Int32,
                });
                self.gen_expr(index)?;
                self.emit_convert_to_var();
                let cv = self.make_stacktop_array_variable(field);
                self.emit_push_variable(&cv);
                self.emit(Instruction::PushArrayFinal);
            }
            Expr::DotArray2dAccess {
                object,
                field,
                index1,
                index2,
            } => {
                self.gen_expr(object)?;
                self.emit(Instruction::Convert {
                    from: DataType::Variable,
                    to: DataType::Int32,
                });
                self.gen_expr(index1)?;
                self.emit_convert_to_var();
                let cv = self.make_stacktop_array_variable_with(field, VariableType::MultiPush);
                self.emit_push_variable(&cv);
                self.emit(Instruction::PushArrayContainer);
                self.gen_expr(index2)?;
                self.emit_convert_to_var();
                self.emit(Instruction::PushArrayFinal);
            }
            Expr::FunctionCall { name, args } => {
                // Push arguments in reverse order
                for arg in args.iter().rev() {
                    self.gen_expr(arg)?;
                    self.emit_convert_to_var();
                }
                let func_ref = self.get_or_create_function(name);
                self.emit(Instruction::Call {
                    function: func_ref,
                    arg_count: args.len() as u16,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
            }
            Expr::MethodCall {
                object,
                method,
                args,
            } => {
                // Push arguments in reverse order
                for arg in args.iter().rev() {
                    self.gen_expr(arg)?;
                    self.emit_convert_to_var();
                }
                // Push the object/instance
                self.gen_expr(object)?;
                self.emit_convert_to_var();
                // Push the function reference
                let func_ref = self.get_or_create_function(method);
                self.emit(Instruction::Push {
                    value: PushValue::Function(func_ref),
                });
                self.emit(Instruction::CallVariable {
                    arg_count: args.len() as u16,
                });
            }
            Expr::Binary { op, lhs, rhs } => {
                self.gen_expr(lhs)?;
                self.emit_convert_to_var();
                self.gen_expr(rhs)?;
                self.emit_convert_to_var();
                self.emit_binary_op(*op);
            }
            Expr::Unary { op, operand } => {
                self.gen_expr(operand)?;
                self.emit_convert_to_var();
                match op {
                    UnaryOp::Negate => {
                        self.emit(Instruction::Negate {
                            data_type: DataType::Variable,
                        });
                    }
                    UnaryOp::Not => {
                        self.emit(Instruction::Not {
                            data_type: DataType::Variable,
                        });
                    }
                    UnaryOp::BitNot => {
                        self.emit(Instruction::Not {
                            data_type: DataType::Variable,
                        });
                    }
                }
            }
            Expr::PreIncrement { operand } => {
                // ++x → push x, push 1, add, pop x, push x
                self.gen_increment_decrement(operand, true, true)?;
            }
            Expr::PreDecrement { operand } => {
                self.gen_increment_decrement(operand, false, true)?;
            }
            Expr::PostIncrement { operand } => {
                self.gen_increment_decrement(operand, true, false)?;
            }
            Expr::PostDecrement { operand } => {
                self.gen_increment_decrement(operand, false, false)?;
            }
            Expr::Ternary {
                cond,
                then_expr,
                else_expr,
            } => {
                let else_label = self.create_label();
                let end_label = self.create_label();

                self.gen_expr(cond)?;
                self.emit(Instruction::Convert {
                    from: DataType::Variable,
                    to: DataType::Bool,
                });
                self.emit_branch(
                    Instruction::BranchUnless { jump_offset: 0 },
                    else_label,
                );
                self.gen_expr(then_expr)?;
                self.emit_convert_to_var();
                self.emit_branch(Instruction::Branch { jump_offset: 0 }, end_label);
                self.place_label(else_label);
                self.gen_expr(else_expr)?;
                self.emit_convert_to_var();
                self.place_label(end_label);
            }
            Expr::Paren(inner) => {
                self.gen_expr(inner)?;
            }
            Expr::EnumAccess { enum_name: _, member: _ } => {
                // Treat enum access as integer 0 for now
                // In practice, enum values should be resolved to their integer values
                self.emit_push_int(0);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
            }
            Expr::NegatedLiteral(n) => {
                self.emit_push_int(-*n);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
            }
            Expr::ArrayLiteral { elements } => {
                // Create array: push each element, then create the array
                // We compile [a, b, c] as a call to an array creation pattern:
                // push 0, conv.i.v, push.i <count>, pushaf for each element
                // Actually, simpler: use CreateArray instruction or build via array_set
                // For now, emit a simple approach: push element count, then push each element
                // The VM way: push each element onto stack, then build array
                // Simplest: just create an empty array and set each element
                // Actually, in GameMaker, array literals are compiled as:
                //   push.i <size>, conv.i.v, pushaf setup
                //   For each element: push element, push.i <index>, popaf
                // Let's use a function-call approach: create an array via built-in
                // Actually, the most compatible approach is to use the array_create builtin
                // or just emit the elements and use a CreateArray-like pattern.
                // For simplicity, we'll compile as:
                //   var __arr; __arr[0] = a; __arr[1] = b; ...
                // But we can't easily create temp vars. Instead, we'll use the array
                // creation pattern that the VM supports:
                // push.i <count>, conv.i.v to reserve, then set each index
                // 
                // Actually the simplest approach that works with the existing instruction set:
                // Emit each element value, then call array_create() with the right arg count
                // But array_create might not exist as a builtin in older versions.
                //
                // Let's just use a minimal approach: push element count, setup array, set each.
                // The GameMaker compiler for [a, b] emits:
                //   push.i 2  (size)
                //   conv.i.v
                //   push.i 0  (first index)
                //   conv.i.v
                //   push <element0>
                //   conv.v.v
                //   pop.v.v [array_var, Array]
                //   ...repeat for each element
                // Since we don't have a temp var name for the array, we use a simpler model:
                // Just push the elements and create via built-in function approach.
                // 
                // For now, a pragmatic approach: compile as a function call to a helper.
                // But the cleanest approach given the instruction set is to just leave 
                // the last element on the stack. Let's use the "push count, then elements" 
                // pattern that array_create_1d would use.
                
                // Push argument count
                self.emit_push_int(elements.len() as i64);
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
                // Push each element
                for (i, elem) in elements.iter().enumerate() {
                    self.gen_expr(elem)?;
                    self.emit_convert_to_var();
                    // Push index
                    self.emit_push_int(i as i64);
                    self.emit(Instruction::Convert {
                        from: DataType::Int32,
                        to: DataType::Variable,
                    });
                }
                // Call array_create with the elements
                let func_ref = self.get_or_create_function("array_create");
                self.emit(Instruction::Call {
                    function: func_ref,
                    arg_count: (1 + elements.len() * 2) as u16,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
            }
            Expr::DsMapAccess { map, key } => {
                // Compile map[? key] as ds_map_find_value(map, key)
                self.gen_expr(map)?;
                self.emit_convert_to_var();
                self.gen_expr(key)?;
                self.emit_convert_to_var();
                let func_ref = self.get_or_create_function("@dsMapFindValue");
                self.emit(Instruction::Call {
                    function: func_ref,
                    arg_count: 2,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Int32,
                    to: DataType::Variable,
                });
            }
        }
        Ok(())
    }

    fn gen_increment_decrement(
        &mut self,
        operand: &Expr,
        is_increment: bool,
        is_pre: bool,
    ) -> Result<()> {
        match operand {
            Expr::Variable { name } => {
                let cv = self.resolve_variable(name)?;
                if is_pre {
                    // ++x: push x, push 1, add, pop x, push x
                    self.emit_push_variable(&cv);
                    self.emit_push_int(1);
                    self.emit(Instruction::Convert {
                        from: DataType::Int32,
                        to: DataType::Variable,
                    });
                    if is_increment {
                        self.emit(Instruction::Add {
                            lhs: DataType::Variable,
                            rhs: DataType::Variable,
                        });
                    } else {
                        self.emit(Instruction::Subtract {
                            lhs: DataType::Variable,
                            rhs: DataType::Variable,
                        });
                    }
                    self.emit_pop_variable(&cv);
                    self.emit_push_variable(&cv);
                } else {
                    // x++: push x, dup, push 1, add, pop x
                    self.emit_push_variable(&cv);
                    self.emit(Instruction::Duplicate {
                        data_type: DataType::Variable,
                        size: 1,
                    });
                    self.emit_push_int(1);
                    self.emit(Instruction::Convert {
                        from: DataType::Int32,
                        to: DataType::Variable,
                    });
                    if is_increment {
                        self.emit(Instruction::Add {
                            lhs: DataType::Variable,
                            rhs: DataType::Variable,
                        });
                    } else {
                        self.emit(Instruction::Subtract {
                            lhs: DataType::Variable,
                            rhs: DataType::Variable,
                        });
                    }
                    self.emit_pop_variable(&cv);
                }
            }
            _ => {
                return Err(err!("Cannot increment/decrement non-variable expression in {}", self.code_name));
            }
        }
        Ok(())
    }

    // ===== Helper methods =====

    fn emit_push_int(&mut self, n: i64) {
        if let Ok(n16) = i16::try_from(n) {
            if (-32..=31).contains(&n16) {
                // Use PushImmediate for small ints
                self.emit(Instruction::PushImmediate { integer: n16 });
                self.emit(Instruction::Convert {
                    from: DataType::Int16,
                    to: DataType::Int32,
                });
            } else if let Ok(n32) = i32::try_from(n) {
                self.emit(Instruction::Push {
                    value: PushValue::Int32(n32),
                });
            } else {
                self.emit(Instruction::Push {
                    value: PushValue::Int64(n),
                });
            }
        } else if let Ok(n32) = i32::try_from(n) {
            self.emit(Instruction::Push {
                value: PushValue::Int32(n32),
            });
        } else {
            self.emit(Instruction::Push {
                value: PushValue::Int64(n),
            });
        }
    }

    fn emit_convert_to_var(&mut self) {
        // Only emit conversion if the top of stack is not already Variable
        // For simplicity, we always emit it; the assembler/runner handles it
        self.emit(Instruction::Convert {
            from: DataType::Variable,
            to: DataType::Variable,
        });
    }

    fn emit_binary_op(&mut self, op: BinaryOp) {
        match op {
            BinaryOp::Add => self.emit(Instruction::Add {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::Subtract => self.emit(Instruction::Subtract {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::Multiply => self.emit(Instruction::Multiply {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::Divide => self.emit(Instruction::Divide {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::Div => self.emit(Instruction::Remainder {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::Mod => self.emit(Instruction::Modulus {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::BitAnd => self.emit(Instruction::And {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::BitOr => self.emit(Instruction::Or {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::BitXor => self.emit(Instruction::Xor {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::ShiftLeft => self.emit(Instruction::ShiftLeft {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::ShiftRight => self.emit(Instruction::ShiftRight {
                lhs: DataType::Variable,
                rhs: DataType::Variable,
            }),
            BinaryOp::Equal => {
                self.emit(Instruction::Compare {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                    comparison_type: ComparisonType::Equal,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
            }
            BinaryOp::NotEqual => {
                self.emit(Instruction::Compare {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                    comparison_type: ComparisonType::NotEqual,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
            }
            BinaryOp::Less => {
                self.emit(Instruction::Compare {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                    comparison_type: ComparisonType::LessThan,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
            }
            BinaryOp::LessEqual => {
                self.emit(Instruction::Compare {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                    comparison_type: ComparisonType::LessOrEqual,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
            }
            BinaryOp::Greater => {
                self.emit(Instruction::Compare {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                    comparison_type: ComparisonType::GreaterThan,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
            }
            BinaryOp::GreaterEqual => {
                self.emit(Instruction::Compare {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                    comparison_type: ComparisonType::GreaterOrEqual,
                });
                self.emit(Instruction::Convert {
                    from: DataType::Bool,
                    to: DataType::Variable,
                });
            }
            BinaryOp::LogicalAnd => {
                // && is short-circuit, but for simplicity we'll use & on booleans
                self.emit(Instruction::And {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                });
            }
            BinaryOp::LogicalOr => {
                self.emit(Instruction::Or {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                });
            }
            BinaryOp::LogicalXor => {
                self.emit(Instruction::Xor {
                    lhs: DataType::Variable,
                    rhs: DataType::Variable,
                });
            }
        }
    }

    fn emit_push_variable(&mut self, cv: &CodeVariable) {
        match cv.instance_type {
            InstanceType::Local => {
                self.emit(Instruction::PushLocal { variable: *cv });
            }
            InstanceType::Global => {
                self.emit(Instruction::PushGlobal { variable: *cv });
            }
            InstanceType::Builtin => {
                self.emit(Instruction::PushBuiltin { variable: *cv });
            }
            _ => {
                self.emit(Instruction::Push {
                    value: PushValue::Variable(*cv),
                });
            }
        }
    }

    fn emit_pop_variable(&mut self, cv: &CodeVariable) {
        self.emit(Instruction::Pop {
            variable: *cv,
            type1: DataType::Variable,
            type2: DataType::Variable,
        });
    }

    // ===== Variable resolution =====

    fn declare_local_var(&mut self, name: &str) {
        if self.local_vars.contains_key(name) {
            return;
        }
        let var_ref = self.get_or_create_var(name, InstanceType::Local);
        self.local_vars.insert(name.to_string(), var_ref);
    }

    fn resolve_variable(&mut self, name: &str) -> Result<CodeVariable> {
        // Check local vars first
        if let Some(&var_ref) = self.local_vars.get(name) {
            return Ok(CodeVariable {
                variable: var_ref,
                variable_type: VariableType::Normal,
                instance_type: InstanceType::Local,
                is_int32: false,
            });
        }

        // Check global vars
        if let Some(&var_ref) = self.global_vars.get(name) {
            return Ok(CodeVariable {
                variable: var_ref,
                variable_type: VariableType::Normal,
                instance_type: InstanceType::Global,
                is_int32: false,
            });
        }

        // Check for argument variables
        if name.starts_with("argument") {
            let var_ref = self.get_or_create_var(name, InstanceType::Argument);
            return Ok(CodeVariable {
                variable: var_ref,
                variable_type: VariableType::Normal,
                instance_type: InstanceType::Argument,
                is_int32: false,
            });
        }

        // Check for builtin variables
        if self.builtin_vars.contains(&name) {
            let var_ref = self.get_or_create_var(name, InstanceType::Builtin);
            return Ok(CodeVariable {
                variable: var_ref,
                variable_type: VariableType::Normal,
                instance_type: InstanceType::Builtin,
                is_int32: false,
            });
        }

        // Check for known object names
        if let Some(&_obj_ref) = self.object_names.get(name) {
            // If it's an object name, it's used as a constant (-1 for the object type)
            // We don't resolve it as a variable; the expression handler should deal with it
        }

        // Default: self scope
        let var_ref = self.get_or_create_var(name, InstanceType::Self_);
        Ok(CodeVariable {
            variable: var_ref,
            variable_type: VariableType::Normal,
            instance_type: InstanceType::Self_,
            is_int32: false,
        })
    }

    fn resolve_array_variable(
        &mut self,
        array_expr: &Expr,
        var_type: VariableType,
    ) -> Result<CodeVariable> {
        match array_expr {
            Expr::Variable { name } => {
                let cv = self.resolve_variable(name)?;
                Ok(CodeVariable {
                    variable_type: var_type,
                    ..cv
                })
            }
            Expr::DotAccess { object: _, field } => {
                let cv = self.make_stacktop_variable(field);
                Ok(CodeVariable {
                    variable_type: var_type,
                    ..cv
                })
            }
            _ => Err(err!("Cannot resolve array variable from expression in {}", self.code_name)),
        }
    }

    fn make_stacktop_variable(&mut self, name: &str) -> CodeVariable {
        let var_ref = self.get_or_create_var(name, InstanceType::Self_);
        CodeVariable {
            variable: var_ref,
            variable_type: VariableType::StackTop,
            instance_type: InstanceType::Self_,
            is_int32: false,
        }
    }

    fn make_stacktop_array_variable(&mut self, name: &str) -> CodeVariable {
        let var_ref = self.get_or_create_var(name, InstanceType::Self_);
        CodeVariable {
            variable: var_ref,
            variable_type: VariableType::Array,
            instance_type: InstanceType::Self_,
            is_int32: false,
        }
    }

    fn make_stacktop_array_variable_with(&mut self, name: &str, var_type: VariableType) -> CodeVariable {
        let var_ref = self.get_or_create_var(name, InstanceType::Self_);
        CodeVariable {
            variable: var_ref,
            variable_type: var_type,
            instance_type: InstanceType::Self_,
            is_int32: false,
        }
    }

    fn get_or_create_var(&mut self, name: &str, instance_type: InstanceType) -> GMRef<Variable> {
        let name_ref = self.gm_data.strings.make(name);
        let version = self.gm_data.meta.version;
        self.gm_data
            .variables
            .make(name_ref, instance_type, version)
            .unwrap_or_else(|_| GMRef::from(self.gm_data.variables.elems.len().saturating_sub(1)))
    }

    fn get_or_create_global_var(&mut self, name: &str) -> GMRef<Variable> {
        let name_ref = self.gm_data.strings.make(name);
        let version = self.gm_data.meta.version;
        let var_ref = self
            .gm_data
            .variables
            .make(name_ref, InstanceType::Global, version)
            .unwrap_or_else(|_| GMRef::from(self.gm_data.variables.elems.len().saturating_sub(1)));
        self.global_vars.insert(name.to_string(), var_ref);
        var_ref
    }

    fn get_or_create_function(&mut self, name: &str) -> GMRef<Function> {
        self.gm_data.functions.make(name, &mut self.gm_data.strings)
    }
}

/// Convert an AssignOp to the corresponding BinaryOp for compound assignments.
fn op_to_binary_op(op: AssignOp) -> BinaryOp {
    match op {
        AssignOp::PlusAssign => BinaryOp::Add,
        AssignOp::MinusAssign => BinaryOp::Subtract,
        AssignOp::StarAssign => BinaryOp::Multiply,
        AssignOp::SlashAssign => BinaryOp::Divide,
        AssignOp::PercentAssign => BinaryOp::Mod,
        AssignOp::AmpAssign => BinaryOp::BitAnd,
        AssignOp::PipeAssign => BinaryOp::BitOr,
        AssignOp::CaretAssign => BinaryOp::BitXor,
        AssignOp::Assign => BinaryOp::Add, // shouldn't happen
    }
}

/// List of known GameMaker builtin variable names.
static BUILTIN_VARS: &[&str] = &[
    "x",
    "y",
    "xprevious",
    "yprevious",
    "xstart",
    "ystart",
    "hspeed",
    "vspeed",
    "direction",
    "speed",
    "friction",
    "gravity",
    "gravity_direction",
    "image_index",
    "image_speed",
    "image_xscale",
    "image_yscale",
    "image_angle",
    "image_alpha",
    "image_blend",
    "mask_index",
    "sprite_index",
    "sprite_width",
    "sprite_height",
    "sprite_xoffset",
    "sprite_yoffset",
    "visible",
    "solid",
    "persistent",
    "depth",
    "object_index",
    "id",
    "alarm",
    "bbox_left",
    "bbox_right",
    "bbox_top",
    "bbox_bottom",
    "layer",
    "path_index",
    "path_position",
    "path_speed",
    "path_positionprevious",
    "path_scale",
    "path_orientation",
    "path_endaction",
    "timeline_index",
    "timeline_position",
    "timeline_speed",
    "timeline_running",
    "timeline_loop",
    "room",
    "room_width",
    "room_height",
    "room_caption",
    "score",
    "lives",
    "health",
    "mouse_x",
    "mouse_y",
    "mouse_button",
    "mouse_last_button",
    "keyboard_key",
    "keyboard_lastkey",
    "keyboard_string",
    "view_enabled",
    "view_visible",
    "view_xview",
    "view_yview",
    "view_wview",
    "view_hview",
    "view_xport",
    "view_yport",
    "view_wport",
    "view_hport",
    "view_angle",
    "view_hborder",
    "view_vborder",
    "view_hspeed",
    "view_vspeed",
    "view_object",
    "view_current",
    "fps",
    "fps_real",
    "current_time",
    "current_year",
    "current_month",
    "current_day",
    "current_weekday",
    "current_hour",
    "current_minute",
    "current_second",
    "event_type",
    "event_number",
    "event_object",
    "event_action",
    "working_directory",
    "temp_directory",
    "program_directory",
    "instance_count",
    "instance_id",
    "argument",
    "argument0",
    "argument1",
    "argument2",
    "argument3",
    "argument4",
    "argument5",
    "argument6",
    "argument7",
    "argument8",
    "argument9",
    "argument10",
    "argument11",
    "argument12",
    "argument13",
    "argument14",
    "argument15",
    "async_load",
    "delta_time",
    "webgl_enabled",
    "os_browser",
    "os_type",
    "os_device",
    "display_aa",
    "browser_width",
    "browser_height",
    "achievement_loaded",
    "phy_speed_x",
    "phy_speed_y",
    "phy_angular_velocity",
    "phy_position_x",
    "phy_position_y",
    "phy_position_xprevious",
    "phy_position_yprevious",
    "phy_angle",
    "phy_fixed_rotation",
    "phy_bullet",
    "phy_active",
    "phy_mass",
    "phy_inertia",
    "phy_com_x",
    "phy_com_y",
    "phy_col_normal_x",
    "phy_col_normal_y",
    "phy_dynamic",
    "phy_angular_damping",
    "phy_linear_damping",
    "phy_sleeping",
];

/// Compile GML source into VM instructions.
pub fn compile(gm_data: &mut GMData, code_name: &str, source: &str) -> Result<Vec<Instruction>> {
    let ctx = CodegenContext::new(gm_data, code_name);
    ctx.compile(source)
}
