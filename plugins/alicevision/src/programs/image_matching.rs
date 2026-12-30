//! `aliceVision_imageMatching`: lists the pairs of images that `featureMatching` should match.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;

use anyhow::{Context, bail, ensure};
use av_camera::CameraModel;
use av_core::IndexT;
use av_features::{DescriberType, Descriptors, read_descriptors};
use av_matching::image_matching::{
    between, exhaustive, keyframes_window, mirrored, sequential, similar,
};
use av_matching::pairs::{self, Pairs};
use av_matching::voctree::{Database, Document, VocabularyTree};
use av_sfmdata::{Parts, SfmData};
use av_system::progress::Progress;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use rayon::prelude::*;

av_core::named_enum! {
    Method as "image matching method" {
        Exhaustive = "Exhaustive",
        VocabularyTree = "VocabularyTree",
        Sequential = "Sequential",
        SequentialAndVocabularyTree = "SequentialAndVocabularyTree",
        Frustum = "Frustum",
        FrustumOrVocabularyTree = "FrustumOrVocabularyTree",
        Mirror = "Mirror",
        KeyframesWindow = "KeyframesWindow",
    }
}

av_core::named_enum! {
    /// Which images to pair when there are two scenes, A and B.
    Mode as "matching mode" {
        WithinAndAcross = "a/a+a/b",
        WithBoth = "a/ab",
        Across = "a/b",
        Within = "a/a",
    }
}

fn command() -> Command {
    // Paths are taken as text, since Meshroom passes empty ones.
    let text = |name: &'static str| Arg::new(name).long(name).default_value("");
    let count = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("count")
            .value_parser(value_parser!(usize))
            .default_value(default)
    };

    Command::new("aliceVision_imageMatching")
        .about("AliceVision imageMatching")
        .next_help_heading("Required parameters")
        .arg(
            text("input")
                .short('i')
                .required(true)
                .default_value(None::<&str>)
                .help("SfMData file."),
        )
        .arg(
            text("output")
                .short('o')
                .required(true)
                .default_value(None::<&str>)
                .help("File to write the list of image pairs to."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("featuresFolders")
                .long("featuresFolders")
                .short('f')
                .value_name("folders")
                .num_args(1..)
                .action(ArgAction::Append)
                .help("Folders with the features. Only used by the vocabulary tree."),
        )
        .arg(
            Arg::new("method")
                .long("method")
                .value_parser(Method::from_str)
                .default_value("VocabularyTree")
                .help(
                    "VocabularyTree (the images that look alike), Sequential (neighbours by \
                     image path), SequentialAndVocabularyTree (both), Exhaustive (every pair), \
                     Frustum (not ported), FrustumOrVocabularyTree, Mirror (each image with \
                     itself), KeyframesWindow (neighbours in time, up to keyframes given as \
                     --inputB).",
                ),
        )
        .arg(count("minNbImages", "200").help(
            "With fewer images than this, the vocabulary tree methods pair every image with \
             every other.",
        ))
        .arg(count("maxDescriptors", "500").help(
            "Vocabulary tree: how many descriptors of each image are looked at. 0 means all.",
        ))
        .arg(count("nbMatches", "50").help(
            "Vocabulary tree: how many of the most alike images to pair each image with. 0 \
             means all.",
        ))
        .arg(count("nbNeighbors", "50").help(
            "Sequential: how many of the following images to pair each image with. 0 means all.",
        ))
        .arg(
            text("tree")
                .short('t')
                .help("Vocabulary tree: the trained tree, for SIFT descriptors."),
        )
        .arg(
            text("weights").short('w').help(
                "Has no effect, as upstream: images are compared without the words' weights.",
            ),
        )
        .next_help_heading("Multiple SfM")
        .arg(text("inputB").help("A second SfMData file."))
        .arg(
            Arg::new("matchingMode")
                .long("matchingMode")
                .value_parser(Mode::from_str)
                .default_value("a/a")
                .help(
                    "With two files A and B: a/a+a/b (A with A and with B), a/ab (the same), \
                     a/b (A with B), a/a (A with A, without a second file).",
                ),
        )
        .arg(text("outputCombinedSfM").help("File to write A and B combined to."))
        .arg(
            av_cli::boolean("removeDuplicates", true)
                .help("Remove from A the views that are also in B."),
        )
        .arg(
            count("nbKeyframes", "1")
                .help("KeyframesWindow: how many keyframes to reach on each side of a view."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(match_images(&matches))
}

/// Reads the parts of a scene that upstream reads here, which is what ends up in the combined
/// file.
fn load(path: &str) -> anyhow::Result<SfmData> {
    let mut data = av_sfmdata::load(Path::new(path))
        .with_context(|| format!("cannot read the SfMData file '{path}'"))?;
    data.landmarks.clear();
    data.ancestors.clear();
    data.rotation_priors.clear();
    data.constraints_2d.clear();
    data.constraint_points.clear();
    Ok(data)
}

/// Decides between the methods that depend on the scenes.
fn select(method: Method, a: &SfmData, b: &SfmData, min_images: usize) -> anyhow::Result<Method> {
    let mut method = method;
    if method == Method::FrustumOrVocabularyTree {
        let posed = a
            .views
            .values()
            .filter(|view| a.camera(view).is_some())
            .count();
        let pinhole = a
            .intrinsics
            .values()
            .all(|intrinsic| intrinsic.model() == CameraModel::Pinhole);
        method = if posed == 0 || !pinhole {
            Method::VocabularyTree
        } else if posed == a.views.len() {
            Method::Frustum
        } else {
            bail!(
                "only {posed} of {} views have a pose: FrustumOrVocabularyTree needs all or none",
                a.views.len()
            );
        };
    }
    let tree = matches!(
        method,
        Method::VocabularyTree | Method::SequentialAndVocabularyTree
    );
    if tree && a.views.len() + b.views.len() < min_images {
        method = Method::Exhaustive;
    }
    Ok(method)
}

/// The descriptor types that a SIFT tree can take, in the order they are looked for.
const KINDS: [DescriberType; 4] = [
    DescriberType::Sift,
    DescriberType::DspSift,
    DescriberType::SiftFloat,
    DescriberType::SiftUpright,
];

/// The words of each view of a scene, from the first of the folders that has its descriptors.
fn documents(
    tree: &VocabularyTree,
    data: &SfmData,
    folders: &[PathBuf],
    limit: usize,
    progress: &Progress,
) -> anyhow::Result<BTreeMap<IndexT, Document>> {
    let views: Vec<IndexT> = data.views.keys().copied().collect();
    let documents = views
        .into_par_iter()
        .map(|view| {
            let (path, kind) = folders
                .iter()
                .chain(&data.features_folders)
                .flat_map(|folder| KINDS.map(|kind| (folder, kind)))
                .map(|(folder, kind)| (folder.join(format!("{view}.{kind}.desc")), kind))
                .find(|(path, _)| path.is_file())
                .with_context(|| {
                    format!("no descriptors of view {view} in the features folders")
                })?;
            let read = read_descriptors(&path, kind == DescriberType::SiftFloat, limit)
                .with_context(|| format!("cannot read '{}'", path.display()))?;
            let document = match &read {
                Descriptors::Bytes(values) => tree.document(values),
                Descriptors::Floats(values) => tree.document(values),
            };
            progress.add(1);
            Ok((view, document))
        })
        .collect::<anyhow::Result<BTreeMap<_, _>>>()?;
    ensure!(!documents.is_empty(), "a scene has no view");
    Ok(documents)
}

/// Pairs each view of `a` with the views most like it, of `a`, of `b` or of both.
fn tree_pairs(
    arguments: &ArgMatches,
    a: &SfmData,
    b: Option<&SfmData>,
    mode: Mode,
    pairs: &mut Pairs,
    progress: &Progress,
) -> anyhow::Result<()> {
    let count = |name| *arguments.get_one::<usize>(name).expect("has a default");
    let text = |name| arguments.get_one::<String>(name).map_or("", String::as_str);

    let path = text("tree");
    ensure!(
        !path.is_empty(),
        "the vocabulary tree methods need a tree, given as --tree"
    );
    let [loading, reading, comparing] = progress.steps([
        ("Load the vocabulary tree", 1.0),
        ("Read the descriptors", 4.0),
        ("Compare the images", 1.0),
    ]);
    loading.start();
    let tree = VocabularyTree::load(Path::new(path))
        .with_context(|| format!("cannot read the vocabulary tree '{path}'"))?;
    if !text("weights").is_empty() {
        tracing::warn!("--weights has no effect: images are compared without the words' weights");
    }

    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;
    let folders: Vec<PathBuf> = arguments
        .get_many::<String>("featuresFolders")
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .collect();
    let limit = count("maxDescriptors");
    loading.then(&reading);
    reading.set_total((a.views.len() + b.map_or(0, |b| b.views.len())) as u64);
    let of_a = documents(&tree, a, &folders, limit, &reading)?;
    let of_b = b
        .map(|b| documents(&tree, b, &folders, limit, &reading))
        .transpose()?
        .unwrap_or_default();

    let databases: &[&[&BTreeMap<IndexT, Document>]] = match mode {
        Mode::Within => &[&[&of_a]],
        Mode::Across => &[&[&of_b]],
        Mode::WithBoth => &[&[&of_a, &of_b]],
        Mode::WithinAndAcross => &[&[&of_a], &[&of_b]],
    };
    reading.then(&comparing);
    comparing.set_total((databases.len() * of_a.len()) as u64);
    for parts in databases {
        let images = parts
            .iter()
            .flat_map(|part| part.iter().map(|(&view, document)| (view, document)))
            .collect();
        let database = Database::new(tree.words(), &images);
        similar(&of_a, &database, count("nbMatches"), pairs, &comparing);
    }
    Ok(())
}

fn match_images(matches: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| matches.get_one::<String>(name).map_or("", String::as_str);
    let count = |name| *matches.get_one::<usize>(name).expect("has a default");
    let method = *matches.get_one::<Method>("method").expect("has a default");
    let mode = *matches
        .get_one::<Mode>("matchingMode")
        .expect("has a default");

    let two = !text("inputB").is_empty();
    if method == Method::KeyframesWindow {
        if !two {
            bail!("the KeyframesWindow method requires the keyframes as --inputB");
        }
    } else if two == (mode == Mode::Within) {
        bail!(
            "matching mode {} does not fit the number of SfMData files",
            mode.name()
        );
    }

    let [reading, selecting, writing] = av_cli::progress().steps([
        ("Read the scenes", 1.0),
        ("Select the pairs", 8.0),
        ("Write the pairs", 1.0),
    ]);
    reading.start();
    let mut a = load(text("input"))?;
    let b = if two {
        load(text("inputB"))?
    } else {
        SfmData::default()
    };
    let remove = matches.get_one::<bool>("removeDuplicates") == Some(&true);
    if two && remove && method != Method::KeyframesWindow {
        a.views.retain(|view, _| !b.views.contains_key(view));
    }

    reading.then(&selecting);
    let method = select(method, &a, &b, count("minNbImages"))?;
    tracing::info!("using the {} method", method.name());
    let mut pairs = Pairs::new();
    match method {
        Method::Exhaustive => {
            if mode != Mode::Across {
                exhaustive(&a, &mut pairs);
            }
            if mode != Mode::Within {
                between(&a, &b, &mut pairs);
            }
        }
        Method::Sequential => sequential(&a, count("nbNeighbors"), &mut pairs),
        Method::Mirror => {
            if two {
                bail!("the Mirror method takes one SfMData file");
            }
            mirrored(&a, &mut pairs);
        }
        Method::KeyframesWindow => {
            keyframes_window(&a, &b, count("nbKeyframes"), &mut pairs)?;
        }
        Method::VocabularyTree | Method::SequentialAndVocabularyTree => {
            if method == Method::SequentialAndVocabularyTree {
                sequential(&a, count("nbNeighbors"), &mut pairs);
            }
            tree_pairs(matches, &a, two.then_some(&b), mode, &mut pairs, &selecting)?;
        }
        Method::Frustum => bail!("the Frustum method is not ported yet"),
        Method::FrustumOrVocabularyTree => unreachable!("decided by `select`"),
    }
    tracing::info!("selected {} image pairs", pairs.len());

    selecting.then(&writing);
    let output = Path::new(text("output"));
    if let Some(folder) = output.parent().filter(|f| !f.as_os_str().is_empty()) {
        fs::create_dir_all(folder)
            .with_context(|| format!("cannot create '{}'", folder.display()))?;
    }
    pairs::write(output, &pairs).with_context(|| format!("cannot write '{}'", output.display()))?;

    let combined = text("outputCombinedSfM");
    if two && !combined.is_empty() {
        let mut data = b;
        data.combine(a)?;
        av_sfmdata::save(&data, Path::new(combined), Parts::ALL)
            .with_context(|| format!("cannot save '{combined}'"))?;
    }
    Ok(())
}
