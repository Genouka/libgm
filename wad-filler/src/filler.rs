// SPDX-License-Identifier: GPL-3.0-only
//! Main fill logic: read GML files, compile to bytecode, fill into GMData.

use std::collections::HashMap;
use std::path::Path;

use libgm::gml::instruction::Instruction;
use libgm::prelude::*;
use libgm::wad::parse::ParsingOptions;

use crate::codegen;

/// Fill a YYC data.win with compiled GML bytecode.
///
/// This function:
/// 1. Parses the YYC data.win
/// 2. Reads all .gml files from the gml_dir
/// 3. For each code entry referenced in the game, finds the matching .gml file
/// 4. Compiles the GML → VM bytecode
/// 5. Creates/updates Code entries and their associated Functions and Variables
/// 6. Builds the output VM data.win
pub fn fill_wad(
    data_win_path: &Path,
    gml_dir: &Path,
    output_path: &Path,
) -> Result<()> {
    log::info!("Parsing YYC data.win: {}", data_win_path.display());

    // Parse the YYC data.win with lenient options since it's YYC
    let mut gm_data = ParsingOptions::LENIENT
        .parse_file(data_win_path)
        .ctx("parsing YYC data.win")?;

    log::info!(
        "Parsed successfully. Game: {}, WAD version: {}",
        gm_data.strings.by_ref(gm_data.general_info.display_name)?,
        gm_data.general_info.wad_version,
    );
    log::info!(
        "  Objects: {}, Scripts: {}, Codes: {}",
        gm_data.game_objects.len(),
        gm_data.scripts.len(),
        gm_data.codes.len(),
    );

    // Collect all code entry names that need bytecode
    let code_entries = collect_code_entries(&gm_data, gml_dir)?;

    log::info!("Found {} code entries that need bytecode", code_entries.len());

    // Read GML files from the directory
    let gml_files = read_gml_files(gml_dir)?;

    log::info!("Found {} GML source files", gml_files.len());

    // Fill in bytecode for each code entry
    let mut compiled_count = 0;
    let mut skipped_count = 0;

    for code_name in &code_entries {
        if let Some(source) = gml_files.get(code_name) {
            log::debug!("Compiling: {code_name}");
            match compile_and_fill(&mut gm_data, code_name, source) {
                Ok(()) => {
                    compiled_count += 1;
                }
                Err(e) => {
                    log::warn!("Failed to compile {code_name}: {}", e.chain());
                    // Still need to create an empty code entry
                    create_empty_code(&mut gm_data, code_name);
                    skipped_count += 1;
                }
            }
        } else {
            log::debug!("No GML file found for code entry: {code_name}");
            // Create a minimal code entry (just exit)
            create_empty_code(&mut gm_data, code_name);
            skipped_count += 1;
        }
    }

    log::info!(
        "Compiled {} entries, skipped/empty {} entries",
        compiled_count,
        skipped_count
    );

    // Build the output data.win
    log::info!("Building output data.win: {}", output_path.display());
    libgm::wad::build::build_file(&gm_data, output_path)
        .ctx("building output data.win")?;

    log::info!("Done! Output written to: {}", output_path.display());

    Ok(())
}

/// Collect all code entry names referenced by game objects and scripts.
fn collect_code_entries(gm_data: &GMData, gml_dir: &Path) -> Result<Vec<String>> {
    let mut code_names = Vec::new();

    // Collect from existing code entries in the data
    for (_, code) in gm_data.codes.element_refs() {
        let name = code.name(&gm_data.strings)?.to_string();
        if !code_names.contains(&name) {
            code_names.push(name);
        }
    }

    // Collect from GML file names in the directory
    if let Ok(entries) = std::fs::read_dir(gml_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "gml") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if !stem.is_empty() && !code_names.contains(&stem.to_string()) {
                        code_names.push(stem.to_string());
                    }
                }
            }
        }
    }

    // Collect from scripts
    for (_, script) in gm_data.scripts.element_refs() {
        let script_name = script.name(&gm_data.strings)?;
        let code_name = format!("gml_Script_{script_name}");
        if !code_names.contains(&code_name) {
            code_names.push(code_name);
        }
    }

    // Collect from global init scripts
    for code_ref in &gm_data.global_init_scripts.elems {
        if let Ok(code) = gm_data.codes.by_ref(*code_ref) {
            let name = code.name(&gm_data.strings)?.to_string();
            if !code_names.contains(&name) {
                code_names.push(name);
            }
        }
    }

    // Also collect from game end scripts
    for code_ref in &gm_data.game_end_scripts.elems {
        if let Ok(code) = gm_data.codes.by_ref(*code_ref) {
            let name = code.name(&gm_data.strings)?.to_string();
            if !code_names.contains(&name) {
                code_names.push(name);
            }
        }
    }

    Ok(code_names)
}

/// Read all .gml files from a directory into a map of code_name → source.
fn read_gml_files(gml_dir: &Path) -> Result<HashMap<String, String>> {
    let mut gml_files = HashMap::new();

    let entries = std::fs::read_dir(gml_dir)
        .ctx_any(|| format!("reading GML directory {}", gml_dir.display()))?;

    for entry in entries {
        let entry = entry.ctx_any("reading directory entry")?;
        let path = entry.path();

        if path.extension().is_some_and(|ext| ext == "gml") {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");

            if !stem.is_empty() {
                let source = std::fs::read_to_string(&path)
                    .ctx_any(|| format!("reading GML file {}", path.display()))?;
                gml_files.insert(stem.to_string(), source);
            }
        }
    }

    Ok(gml_files)
}

/// Compile a GML source and fill it into the GMData as a code entry.
fn compile_and_fill(gm_data: &mut GMData, code_name: &str, source: &str) -> Result<()> {
    let instructions = codegen::compile(gm_data, code_name, source)
        .ctx(|| format!("compiling GML for {code_name}"))?;

    // Create or update the code entry
    let code_ref = gm_data.make_code(code_name, instructions);

    log::trace!("Created code entry {code_name} (ref: {code_ref:?})");

    // If this is a script code, also update the script
    if let Some(script_name) = code_name.strip_prefix("gml_Script_") {
        // Ensure the function exists
        gm_data.functions.make(script_name, &mut gm_data.strings);

        // Ensure the script entry exists if not already
        if gm_data.scripts.ref_by_name(script_name, &gm_data.strings).is_err() {
            let name = gm_data.strings.make(script_name);
            let script = libgm::wad::elem::script::Script {
                name,
                is_constructor: false,
                code: code_ref,
            };
            gm_data.scripts.push(script);
            log::trace!("Created script entry {script_name}");
        }
    }

    Ok(())
}

/// Create a minimal code entry (just an exit instruction).
fn create_empty_code(gm_data: &mut GMData, code_name: &str) {
    let instructions = vec![Instruction::Exit];
    let _ = gm_data.make_code(code_name, instructions);
}
