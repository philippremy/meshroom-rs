//! Upstream's `meshroom_compute`: computes a project that is saved.

use std::path::{Path, PathBuf};

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use meshroom_core::{
    Project, Status,
    compute::{Options, Part},
    evaluate, node_status, registry,
};

use crate::{execute, flag};

pub fn command() -> Command {
    let value = |name: &'static str, shown: &'static str, help: &'static str| {
        Arg::new(name).long(name).value_name(shown).help(help)
    };
    Command::new("meshroom_compute")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Computes a Meshroom project.")
        .infer_long_args(true)
        .arg(
            Arg::new("graphFile")
                .value_name("PROJECT.mg")
                .help("The project file")
                .required(true)
                .value_parser(value_parser!(PathBuf)),
        )
        .arg(
            value(
                "node",
                "NODE",
                "Compute this node only: what it depends on has to be computed already",
            )
            .conflicts_with("toNode"),
        )
        .arg(value(
            "toNode",
            "NODE",
            "Compute this node and what it depends on",
        ))
        .arg(flag(
            "forceStatus",
            "Compute even what is said to be submitted or running",
        ))
        .arg(flag(
            "forceCompute",
            "Compute even what is computed already",
        ))
        .arg(value("cache", "FOLDER", "Use this cache folder").value_parser(value_parser!(PathBuf)))
        .arg(
            value(
                "iteration",
                "N",
                "With --node: compute this chunk only, the first being 0",
            )
            .short('i')
            .allow_negative_numbers(true)
            .value_parser(value_parser!(i64))
            .requires("node"),
        )
        .arg(
            flag(
                "preprocess",
                "With --node: only what comes before its chunks",
            )
            .requires("node"),
        )
        .arg(
            flag(
                "postprocess",
                "With --node: only what comes after its chunks (no node has that)",
            )
            .requires("node"),
        )
        .arg(flag(
            "printProcessLogs",
            "With --node: print the node's log while it is computed",
        ))
        .arg(flag(
            "extern",
            "On a render farm: keep what its submitter wrote of the node",
        ))
        .arg(
            Arg::new("inCurrentEnv")
                .long("inCurrentEnv")
                .help("Accepted as upstream has it; nodes have no environments of their own here")
                .action(ArgAction::SetTrue),
        )
        .args(crate::download_arguments())
        .arg(crate::verbose("info"))
}

pub fn run(arguments: &ArgMatches) -> Result<(), String> {
    let given = arguments.get_one::<PathBuf>("graphFile").expect("required");
    let failed = |error: &dyn std::fmt::Display| format!("{}: {error}", given.display());
    let path = std::path::absolute(given).map_err(|e| failed(&e))?;
    let project = Project::load(&path).map_err(|e| failed(&e))?;
    let cache = match arguments.get_one::<PathBuf>("cache") {
        Some(cache) => std::path::absolute(cache).map_err(|e| e.to_string())?,
        None => project.cache_dir(&path),
    };
    let mut options = Options {
        force: arguments.get_flag("forceCompute"),
        force_status: arguments.get_flag("forceStatus"),
        external: arguments.get_flag("extern"),
        ..Options::default()
    };
    let find = |name: &String| project.find_node(name).map_err(|e| e.to_string());
    if let Some(name) = arguments.get_one::<String>("node") {
        let name = find(name)?;
        // As upstream, -1 is for all of them.
        options.part = match arguments.get_one::<i64>("iteration") {
            _ if arguments.get_flag("preprocess") => Part::Preprocess,
            _ if arguments.get_flag("postprocess") => {
                println!("{name}: nothing comes after its chunks.");
                return Ok(());
            }
            None | Some(-1) => Part::All,
            Some(&chunk) => {
                Part::Chunk(usize::try_from(chunk).map_err(|_| format!("no chunk {chunk}"))?)
            }
        };
        return node(arguments, &project, &cache, name, options);
    }
    let targets: Vec<String> = arguments
        .get_one::<String>("toNode")
        .map(find)
        .transpose()?
        .into_iter()
        .collect();
    execute::graph(arguments, &project, &cache, &targets, options)
}

/// Computes one node, after what it depends on.
fn node(
    arguments: &ArgMatches,
    project: &Project,
    cache: &Path,
    name: String,
    options: Options,
) -> Result<(), String> {
    let mut context = crate::context(cache);
    let evaluation = evaluate(project, registry(), &context);
    let mut missing = Vec::new();
    for (_, source) in project.links(&name) {
        let source = source.split_once('.').map_or(&*source, |(node, _)| node);
        let Some((_, Ok(node))) = evaluation.iter().find(|(n, _)| n == source) else {
            continue;
        };
        let computed = node.desc.mr_node_type.is_computed();
        if computed && node_status(Path::new(&node.internal_folder)).status != Status::Success {
            missing.push(source.to_owned());
        }
    }
    missing.sort();
    missing.dedup();
    if !missing.is_empty() {
        return Err(format!(
            "{name} depends on nodes that are not computed: {}",
            missing.join(", ")
        ));
    }
    let (_, node) = evaluation
        .iter()
        .find(|(n, _)| *n == name)
        .expect("it is in the project");
    let node = node.as_ref().map_err(|e| format!("{name}: {e}"))?;
    if !node.desc.mr_node_type.is_computed() {
        println!("{name}: there is nothing to compute.");
        return Ok(());
    }
    if crate::download(arguments, project, &context, std::slice::from_ref(&name))? {
        context = crate::context(cache);
    }
    let print = arguments.get_flag("printProcessLogs");
    execute::run(project, context, vec![name], options, print)
}
