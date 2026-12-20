//! What upstream's nodes do in Python when they are computed: the files they
//! write before their program runs, and the nodes that are Python code.

use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
};

use av_core::IndexT;
use av_sfmdata::{CameraPose, Parts, SfmData, SubPoseStatus};
use serde_json::{Map, Value, json};

use crate::{
    evaluate::{Attribute, Data, Node, find},
    python,
};

/// Whether an attribute has its default value: a list when empty, a group
/// when all its parts have theirs (upstream's `isDefault`).
fn is_default(attribute: &Attribute) -> bool {
    match &attribute.data {
        Data::List(items) => items.is_empty(),
        Data::Group(items) => items.iter().all(is_default),
        Data::Value(value) => {
            let default = attribute.desc.value.as_ref().unwrap_or(&Value::Null);
            match (value.as_f64(), default.as_f64()) {
                (Some(a), Some(b)) => a == b,
                _ => value == default,
            }
        }
    }
}

/// Upstream's `getPrimitiveValue`: the value, or with `all` false only what
/// differs from the defaults.
fn primitive(attribute: &Attribute, all: bool) -> Value {
    let kept = |item: &&Attribute| all || !is_default(item);
    match &attribute.data {
        Data::Value(value) => value.clone(),
        Data::List(items) => items
            .iter()
            .filter(kept)
            .map(|i| primitive(i, all))
            .collect(),
        Data::Group(items) => Value::Object(
            items
                .iter()
                .filter(kept)
                .map(|i| (i.name.clone(), primitive(i, all)))
                .collect::<Map<_, _>>(),
        ),
    }
}

/// The `viewpoints.sfm` that `CameraInit` reads, made from its viewpoints and
/// intrinsics (upstream's `createViewpointsFile`); none without viewpoints.
pub fn viewpoints_file(node: &Node) -> Option<Value> {
    let viewpoints = find(node.inputs.iter(), "viewpoints")?;
    if matches!(&viewpoints.data, Data::List(items) if items.is_empty()) {
        return None;
    }
    let pair = |value: &Value| json!([value["x"], value["y"]]);
    let mut intrinsics = Vec::new();
    if let Some(attribute) = find(node.inputs.iter(), "intrinsics") {
        for mut intrinsic in primitive(attribute, true)
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            let Some(fields) = intrinsic.as_object_mut() else {
                continue;
            };
            for name in ["principalPoint", "undistortionOffset"] {
                let value = pair(&fields[name]);
                fields.insert(name.into(), value);
            }
            fields.insert("undistortionType".into(), "none".into());
            // The prior is kept as an initial focal length, -1 when unused.
            let prior = fields.remove("useFocalLengthPrior") == Some(Value::Bool(true));
            let initial = if prior {
                fields["focalLength"].clone()
            } else {
                json!(-1.0)
            };
            fields.insert("initialFocalLength".into(), initial);
            intrinsics.push(intrinsic);
        }
    }
    let mut views = primitive(viewpoints, false)
        .as_array()
        .cloned()
        .unwrap_or_default();
    for view in &mut views {
        if let Some(metadata) = view.get_mut("metadata") {
            let parsed = metadata.as_str().and_then(|t| serde_json::from_str(t).ok());
            *metadata = parsed.unwrap_or(Value::Object(Map::new()));
        }
    }
    Some(json!({
        "version": [1, 2, 13],
        "views": views,
        "intrinsics": intrinsics,
        "featureFolder": "",
        "matchingFolder": "",
    }))
}

/// The node types that are Python code upstream and are computed here.
const PORTED: [&str; 3] = ["SfMChecking", "SfMPoseFlattening", "SfMRigApplying"];

/// Whether a node that is Python code upstream can be computed here.
pub fn ported(node: &Node) -> bool {
    PORTED.contains(&node.desc.name.as_str())
}

/// Computes a chunk of a node that is Python code upstream, telling its log.
pub fn run(node: &Node, _chunk: usize, log: &mut dyn Write) -> Result<(), String> {
    let mut log = Log(log);
    let result = match node.desc.name.as_str() {
        "SfMChecking" => sfm_checking(node, &mut log),
        "SfMPoseFlattening" => sfm_pose_flattening(node, &mut log),
        "SfMRigApplying" => sfm_rig_applying(node, &mut log),
        other => Err(format!("{other} is not ported yet")),
    };
    if let Err(error) = &result {
        log.line("error", error);
    }
    result
}

/// A chunk's log, its lines as AliceVision's programs write theirs.
struct Log<'a>(&'a mut dyn Write);

impl Log<'_> {
    fn line(&mut self, level: &str, text: &str) {
        let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
        let now = now.strftime("%H:%M:%S.%6f");
        let _ = writeln!(self.0, "[{now}][{level}] {text}");
    }

    fn info(&mut self, text: &str) {
        self.line("info", text);
    }
}

/// An attribute's path value: an input or an output.
fn path(node: &Node, name: &str) -> Result<PathBuf, String> {
    let attribute = find(node.inputs.iter().chain(&node.outputs), name)
        .ok_or_else(|| format!("no attribute {name}"))?;
    match attribute.value() {
        Value::String(text) if !text.is_empty() => Ok(text.into()),
        _ => Err(format!("{name} is not given")),
    }
}

fn load(file: &Path, log: &mut Log) -> Result<SfmData, String> {
    let data =
        av_sfmdata::load(file).map_err(|e| format!("Cannot open {}: {e}", file.display()))?;
    log.info(&format!("Opened sfmData at {}", file.display()));
    Ok(data)
}

fn save(data: &SfmData, file: &Path) -> Result<(), String> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    av_sfmdata::save(data, file, Parts::ALL).map_err(|e| format!("{}: {e}", file.display()))
}

/// Fails when too few of the views have a pose and an intrinsic; else
/// writes the scene as it is.
fn sfm_checking(node: &Node, log: &mut Log) -> Result<(), String> {
    let data = load(&path(node, "input")?, log)?;
    let total = data.views.len();
    let valid = (data.views.values())
        .filter(|v| data.camera(v).is_some())
        .count();
    // Upstream divides by zero here.
    if total == 0 {
        return Err("The scene has no views".into());
    }
    let ratio = 100.0 * valid as f64 / total as f64;
    log.info(&format!("Total views: {total}"));
    log.info(&format!("Reconstructed views: {valid}"));
    log.info(&format!(
        "Percentage of reconstructed views: {}",
        python::float(ratio)
    ));
    let expected = find(&node.inputs, "poseCompletion")
        .and_then(|a| a.value().as_f64())
        .unwrap_or(0.0);
    if ratio < expected {
        log.line(
            "error",
            "Percentage of reconstructed views is insufficient.",
        );
        return Err(format!(
            "Expected {}, got {}.",
            python::float(expected),
            python::float(ratio)
        ));
    }
    save(&data, &path(node, "output")?)
}

/// Each view's camera becomes a pose of its own; the rigs are gone.
fn sfm_pose_flattening(node: &Node, log: &mut Log) -> Result<(), String> {
    let mut data = load(&path(node, "input")?, log)?;
    flatten(&mut data);
    save(&data, &path(node, "output")?)
}

fn flatten(data: &mut SfmData) {
    let poses: BTreeMap<IndexT, CameraPose> = (data.views.iter())
        .filter_map(|(&id, view)| Some((id, data.pose_of(view)?)))
        .collect();
    for (&id, view) in &mut data.views {
        view.pose = Some(id);
        view.rig = None;
    }
    data.rigs.clear();
    data.poses = poses;
}

/// Takes a calibrated rig's intrinsics, and its sub-poses as the poses of
/// the views.
fn sfm_rig_applying(node: &Node, log: &mut Log) -> Result<(), String> {
    let mut data = load(&path(node, "input")?, log)?;
    let calibrated = load(&path(node, "rig")?, log)?;
    apply_rig(&mut data, calibrated)?;
    save(&data, &path(node, "output")?)
}

fn apply_rig(data: &mut SfmData, calibrated: SfmData) -> Result<(), String> {
    if data.intrinsics.len() != calibrated.intrinsics.len() {
        return Err("Incompatible number of intrinsics".into());
    }
    data.intrinsics = calibrated.intrinsics;
    let [rig] = Vec::from_iter(calibrated.rigs.values())
        .try_into()
        .map_err(|_| "Invalid number of rigs")?;
    if rig.sub_poses.len() != data.views.len() {
        return Err("Invalid number of views".into());
    }
    if (rig.sub_poses.iter()).any(|s| s.status == SubPoseStatus::Uninitialized) {
        return Err("Rig is not calibrated".into());
    }
    for (&id, view) in &mut data.views {
        let sub_pose = (view.rig)
            .and_then(|member| rig.sub_poses.get(member.sub_pose as usize))
            .ok_or_else(|| format!("View {id} has no place in the rig"))?;
        data.poses.insert(
            id,
            CameraPose {
                pose: sub_pose.pose.clone(),
                locked: false,
                rotation_only: false,
                removable: true,
                uncertainty: [0.0; 6],
            },
        );
        view.pose = Some(id);
        view.rig = None;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTRINSIC: &str = r#"{"intrinsicId": "0", "width": "100", "height": "100",
        "sensorWidth": "4.89", "sensorHeight": "3.6675", "serialNumber": "s", "type": "pinhole",
        "offsetLocked": "false", "scaleLocked": "false", "distortionLocked": "false",
        "initializationMode": "estimated", "initialFocalLength": "4", "focalLength": "4",
        "pixelRatio": "1", "pixelRatioLocked": "true", "principalPoint": ["0", "0"],
        "distortionInitializationMode": "none", "distortionParams": ["0", "0", "0"],
        "undistortionOffset": ["0", "0"], "undistortionParams": "",
        "distortionType": "radialk3", "undistortionType": "none", "locked": "false"}"#;

    fn view(id: u32, pose: Option<u32>, rig: Option<(u32, u32)>) -> String {
        let pose = pose.map_or(String::new(), |p| format!(r#""poseId": "{p}","#));
        let rig = rig.map_or(String::new(), |(r, s)| {
            format!(r#""rigId": "{r}", "subPoseId": "{s}", "isPoseIndependant": "false","#)
        });
        format!(
            r#"{{"viewId": "{id}", {pose} {rig} "intrinsicId": "0",
                "path": "/i/{id}.jpg", "width": "100", "height": "100", "metadata": {{}}}}"#
        )
    }

    fn pose(rotation: [f64; 9], center: [f64; 3]) -> String {
        format!(r#"{{"rotation": {rotation:?}, "center": {center:?}}}"#)
    }

    const TURNED: [f64; 9] = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    const SAME: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

    /// Two views on a rig turned about z, one on its own, one without pose.
    fn scene(folder: &Path, name: &str, poses: bool, status: &str) -> PathBuf {
        let views = [
            view(1, Some(10), Some((0, 0))),
            view(2, Some(10), Some((0, 1))),
            view(3, Some(20), None),
            view(4, None, None),
        ];
        let poses = if poses {
            format!(
                r#"[{{"poseId": "10", "pose": {{"transform": {}, "locked": "1"}}}},
                    {{"poseId": "20", "pose": {{"transform": {}}}}}]"#,
                pose(TURNED, [1.0, 2.0, 3.0]),
                pose(SAME, [5.0, 5.0, 5.0])
            )
        } else {
            "[]".into()
        };
        let text = format!(
            r#"{{"version": ["1", "2", "14"], "views": [{}], "intrinsics": [{INTRINSIC}],
                "poses": {poses}, "rigs": [{{"rigId": "0", "subPoses": [
                    {{"status": "{status}", "pose": {}}},
                    {{"status": "{status}", "pose": {}}}]}}]}}"#,
            views.join(","),
            pose(SAME, [0.0, 0.0, 0.0]),
            pose(SAME, [1.0, 0.0, 0.0]),
        );
        let path = folder.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn folder(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/test-process")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn poses_flattened() {
        let dir = folder("flatten");
        let mut data = av_sfmdata::load(&scene(&dir, "in.sfm", true, "estimated")).unwrap();
        flatten(&mut data);
        save(&data, &dir.join("out.sfm")).unwrap();
        let data = av_sfmdata::load(&dir.join("out.sfm")).unwrap();
        assert!(data.rigs.is_empty());
        assert!(data.views.values().all(|v| v.rig.is_none()));
        assert_eq!(Vec::from_iter(data.poses.keys().copied()), [1, 2, 3]);
        assert_eq!(data.views[&4].pose, Some(4));
        // The rig's pose and flags, and for the second view its place in the rig:
        // one unit along the rig's x, which is the world's -y.
        let rig = &data.poses[&1];
        assert!(rig.locked);
        assert_eq!(rig.pose.center, nalgebra::Vector3::new(1.0, 2.0, 3.0));
        let second = &data.poses[&2].pose;
        assert_eq!(second.rotation, rig.pose.rotation);
        assert!((second.center - nalgebra::Vector3::new(1.0, 1.0, 3.0)).norm() < 1e-12);
        assert_eq!(
            data.poses[&3].pose.center,
            nalgebra::Vector3::new(5.0, 5.0, 5.0)
        );
    }

    #[test]
    fn rig_applied() {
        let dir = folder("rig");
        let input = scene(&dir, "in.sfm", false, "uninitialized");
        let calibrated = scene(&dir, "rig.sfm", true, "estimated");
        let mut data = av_sfmdata::load(&input).unwrap();
        // As many sub-poses as views, as upstream wants.
        data.views.retain(|&id, _| id <= 2);
        let rig = av_sfmdata::load(&calibrated).unwrap();
        apply_rig(&mut data, rig.clone()).unwrap();
        assert_eq!(
            data.poses[&2].pose.center,
            nalgebra::Vector3::new(1.0, 0.0, 0.0)
        );
        assert_eq!(data.views[&2].pose, Some(2));
        assert!(data.views.values().all(|v| v.rig.is_none()));

        let mut uncalibrated = rig.clone();
        uncalibrated.rigs.get_mut(&0).unwrap().sub_poses[1].status = SubPoseStatus::Uninitialized;
        let mut data = av_sfmdata::load(&input).unwrap();
        data.views.retain(|&id, _| id <= 2);
        assert_eq!(
            apply_rig(&mut data.clone(), uncalibrated),
            Err("Rig is not calibrated".into())
        );
        let mut all = av_sfmdata::load(&input).unwrap();
        assert_eq!(
            apply_rig(&mut all, rig),
            Err("Invalid number of views".into())
        );
    }

    /// Through the node: views with a camera, against `poseCompletion`.
    #[test]
    fn sfm_checked() {
        let dir = folder("checking");
        let input = scene(&dir, "in.sfm", true, "estimated");
        let check = |completion: f64| {
            let project = crate::Project::parse(&format!(
                r#"{{"header": {{}}, "graph": {{"SfMChecking_1": {{"nodeType": "SfMChecking",
                    "inputs": {{"input": {:?}, "poseCompletion": {completion}}}}}}}}}"#,
                input.to_str().unwrap()
            ))
            .unwrap();
            let context = crate::Context {
                cache_dir: dir.join("cache").to_str().unwrap().into(),
                ..crate::Context::default()
            };
            let (_, node) = crate::evaluate(&project, crate::builtin(), &context).remove(0);
            let node = node.unwrap();
            assert!(ported(&node));
            let mut log = Vec::new();
            let result = run(&node, 0, &mut log);
            (
                result,
                String::from_utf8(log).unwrap(),
                path(&node, "output").unwrap(),
            )
        };
        // Three of the four views have a camera.
        let (result, log, output) = check(75.0);
        assert_eq!(result, Ok(()), "{log}");
        assert!(
            log.contains("[info] Percentage of reconstructed views: 75.0"),
            "{log}"
        );
        assert_eq!(av_sfmdata::load(&output).unwrap().views.len(), 4);
        std::fs::remove_file(&output).unwrap();
        let (result, log, output) = check(80.0);
        assert_eq!(result, Err("Expected 80.0, got 75.0.".into()));
        assert!(log.contains("[error] Percentage of reconstructed views is insufficient."));
        assert!(!output.exists());
    }
}
