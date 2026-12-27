//! How far a node is computed, from the files in its cache folder.
//!
//! As upstream, `nodeStatus` says how many chunks there are and each has a
//! `<chunk>.status`.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    /// Never computed.
    #[default]
    None,
    Submitted,
    Running,
    Error,
    Stopped,
    Killed,
    Success,
}

impl Status {
    fn parse(text: Option<&str>) -> Status {
        match text {
            Some("SUBMITTED") => Status::Submitted,
            Some("RUNNING") => Status::Running,
            Some("ERROR") => Status::Error,
            Some("STOPPED") => Status::Stopped,
            Some("KILLED") => Status::Killed,
            Some("SUCCESS") => Status::Success,
            _ => Status::None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeStatus {
    /// Of the node as a whole.
    pub status: Status,
    /// Empty when the chunks are not known yet.
    pub chunks: Vec<Status>,
    /// Where it was computed, as upstream's `jobName`: `LOCAL`, a render farm's job, or
    /// `NONE`.
    pub job: String,
}

/// The status of the node whose cache folder this is.
pub fn node_status(folder: &Path) -> NodeStatus {
    let node = read(&folder.join("nodeStatus"));
    // A node that is not split does not say how many chunks it has: it has one.
    let one = chunk_file(folder, 0, "status").map_or(0, |_| 1);
    let count = node["chunksNbBlocks"].as_u64().unwrap_or(one);
    // A corrupt count must not allocate without end.
    let chunks: Vec<Status> = (0..count.min(100_000) as usize)
        .map(|i| {
            let file = chunk_file(folder, i, "status");
            Status::parse(file.map(|f| read(&f)).unwrap_or_default()["status"].as_str())
        })
        .collect();
    let status = if chunks.is_empty() {
        Status::parse(node["status"].as_str())
    } else {
        whole(&chunks)
    };
    let job = match node["execMode"].as_str() {
        Some("LOCAL") => "LOCAL".to_owned(),
        Some("EXTERN") => node["jobName"].as_str().unwrap_or_default().to_owned(),
        _ => "NONE".to_owned(),
    };
    NodeStatus {
        status,
        chunks,
        job,
    }
}

/// A chunk's `status` or `log` file, if there is one. Older caches name the file
/// of an only chunk without its number.
pub fn chunk_file(folder: &Path, chunk: usize, name: &str) -> Option<PathBuf> {
    let numbered = folder.join(format!("{chunk}.{name}"));
    if numbered.is_file() {
        return Some(numbered);
    }
    Some(folder.join(name)).filter(|plain| chunk == 0 && plain.is_file())
}

fn read(path: &Path) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Upstream's `aggregateChunksStatus`.
fn whole(chunks: &[Status]) -> Status {
    if let [only] = chunks {
        return *only;
    }
    let first = [
        Status::Error,
        Status::Stopped,
        Status::Killed,
        Status::Running,
        Status::Submitted,
    ]
    .into_iter()
    .find(|status| chunks.contains(status));
    first.unwrap_or(if chunks.iter().all(|&s| s == Status::Success) {
        Status::Success
    } else {
        Status::None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_of_a_node() {
        use Status::*;
        assert_eq!(whole(&[Success, Success]), Success);
        assert_eq!(whole(&[Success, None]), None);
        assert_eq!(whole(&[Running, Error, Success]), Error);
        assert_eq!(whole(&[Submitted, Running]), Running);
        assert_eq!(whole(&[Killed]), Killed);
        let missing = node_status(Path::new("/nowhere/at/all"));
        assert_eq!((missing.status, missing.chunks.len()), (None, 0));
        assert_eq!(missing.job, "NONE");
    }
}
