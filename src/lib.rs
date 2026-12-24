use std::collections::{HashMap, HashSet};

use rstx::ParseOptions;
use wasm_minimal_protocol::*;

initiate_protocol!();

struct Sources {
    files: HashMap<String, String>,
    current: String,
}

impl rstx::FileResolver for Sources {
    fn read(&self, request: &rstx::FileRequest<'_>) -> Result<Vec<u8>, rstx::FileError> {
        let source = self
            .files
            .get(request.path)
            .ok_or(rstx::FileError::NotFound)?;
        if source.len() > request.max_bytes {
            return Err(rstx::FileError::TooLarge);
        }
        Ok(source.as_bytes().to_vec())
    }
}

impl rstx::XrefResolver for Sources {
    fn resolve(&self, request: &rstx::XrefRequest<'_>) -> Option<rstx::Xref> {
        if request.domain != "std" || request.kind != "doc" {
            return None;
        }
        let target = format!(
            "{}.rst",
            request
                .target
                .strip_suffix(".rst")
                .unwrap_or(request.target)
        );
        let path = relative_path(&self.current, &target);
        self.files
            .contains_key(&path)
            .then(|| rstx::Xref::new(path))
    }
}

#[wasm_func]
pub fn parse(src: &[u8], source_files: &[u8]) -> Result<Vec<u8>, String> {
    let src = std::str::from_utf8(src).map_err(|e| e.to_string())?;
    let source_files: HashMap<String, String> =
        serde_json::from_slice(source_files).map_err(|e| e.to_string())?;
    let sources = Sources {
        files: source_files,
        current: String::new(),
    };

    let mut opts = ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    opts.file_insertion_enabled = true;
    opts.raw_enabled = true;

    let mut host = rstx::Host::default();
    host.files = Some(&sources);
    host.xrefs = Some(&sources);

    let doc = rstx::parse_with(src, &opts, &host).map_err(|e| e.to_string())?;
    serde_json::to_vec(&doc).map_err(|e| e.to_string())
}

// Resolve Sphinx document names relative to the document containing the toctree.
fn relative_path(current: &str, target: &str) -> String {
    let base = current.rsplit_once('/').map_or("", |(dir, _)| dir);
    let joined = if target.starts_with('/') {
        target.trim_start_matches('/').to_owned()
    } else if base.is_empty() {
        target.to_owned()
    } else {
        format!("{base}/{target}")
    };
    let mut parts = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

// Collect only references generated inside toctrees, not ordinary links.
fn toctree_documents(node: &serde_json::Value, in_toctree: bool, result: &mut Vec<String>) {
    let in_toctree = in_toctree
        || node
            .pointer("/attributes/toctree")
            .and_then(|v| v.as_bool())
            == Some(true);
    if in_toctree && node.get("type").and_then(|v| v.as_str()) == Some("reference") {
        if node
            .pointer("/attributes/internal")
            .and_then(|v| v.as_bool())
            == Some(true)
        {
            if let Some(path) = node.pointer("/attributes/refuri").and_then(|v| v.as_str()) {
                if path.ends_with(".rst") {
                    result.push(path.to_owned());
                }
            }
        }
    }
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for child in children {
            toctree_documents(child, in_toctree, result);
        }
    }
}

fn assemble_document(
    path: &str,
    depth: usize,
    prelude: &str,
    sources: &mut Sources,
    visited: &mut HashSet<String>,
    active: &mut HashSet<String>,
    documents: &mut Vec<serde_json::Value>,
    messages: &mut Vec<String>,
) -> Result<(), String> {
    if active.contains(path) {
        messages.push(format!("Circular toctree reference to {path}"));
        return Ok(());
    }
    if !visited.insert(path.to_owned()) {
        messages.push(format!("Repeated document omitted: {path}"));
        return Ok(());
    }
    let Some(source) = sources.files.get(path) else {
        messages.push(format!("Missing document: {path}"));
        return Ok(());
    };
    let input = format!("{prelude}\n\n{source}");
    sources.current = path.to_owned();
    let mut opts = ParseOptions::default();
    opts.dialect = rstx::Dialect::SphinxSubset;
    opts.file_insertion_enabled = true;
    opts.raw_enabled = true;
    opts.source_name = path.to_owned();
    let mut host = rstx::Host::default();
    host.files = Some(sources);
    host.xrefs = Some(sources);
    let doc = rstx::parse_with(&input, &opts, &host).map_err(|e| format!("{path}: {e}"))?;
    let parsed = serde_json::to_value(&doc).map_err(|e| e.to_string())?;
    let mut children = Vec::new();
    toctree_documents(&parsed["document"], false, &mut children);
    let mut document = serde_json::Map::new();
    document.insert("path".into(), path.into());
    document.insert("depth".into(), depth.into());
    document.insert("parsed".into(), parsed);
    documents.push(serde_json::Value::Object(document));
    active.insert(path.to_owned());
    for child in children {
        assemble_document(
            &child,
            depth + 1,
            prelude,
            sources,
            visited,
            active,
            documents,
            messages,
        )?;
    }
    active.remove(path);
    Ok(())
}

// Mirror the renderer's skipped subtrees: their IDs do not create Typst labels.
fn is_hidden(node: &serde_json::Value) -> bool {
    let kind = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    matches!(
        kind,
        "comment" | "docinfo" | "substitution_definition" | "target" | "system_message"
    ) || node
        .pointer("/attributes/toctree")
        .and_then(|v| v.as_bool())
        == Some(true)
        || node
            .pointer("/attributes/classes")
            .and_then(|v| v.as_array())
            .is_some_and(|classes| {
                classes
                    .iter()
                    .any(|v| v.as_str() == Some("system-messages"))
            })
}

fn collect_rendered_ids(node: &serde_json::Value, ids: &mut HashSet<String>) {
    if is_hidden(node) {
        return;
    }
    if let Some(values) = node.pointer("/attributes/ids").and_then(|v| v.as_array()) {
        ids.extend(values.iter().filter_map(|v| v.as_str().map(str::to_owned)));
    }
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for child in children {
            collect_rendered_ids(child, ids);
        }
    }
}

// Annotate only destinations for which the Typst renderer creates a label.
fn prepare_references(
    node: &mut serde_json::Value,
    path: &str,
    ids: &HashSet<String>,
    paths: &HashSet<String>,
) {
    if is_hidden(node) {
        return;
    }
    if node.get("type").and_then(|v| v.as_str()) == Some("reference") {
        let uri = node
            .pointer("/attributes/refuri")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let refid = node
            .pointer("/attributes/refid")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let destination = if uri.starts_with("https://")
            || uri.starts_with("http://")
            || uri.starts_with("mailto:")
        {
            Some(serde_json::json!({"kind": "external", "target": uri}))
        } else if ids.contains(refid) {
            Some(serde_json::json!({"kind": "internal", "target": format!("node:{path}:{refid}")}))
        } else if paths.contains(uri) {
            Some(serde_json::json!({"kind": "internal", "target": format!("document:{uri}")}))
        } else {
            None
        };
        if let Some(destination) = destination {
            node["render_link"] = destination;
        }
    }
    if let Some(children) = node.get_mut("children").and_then(|v| v.as_array_mut()) {
        for child in children {
            prepare_references(child, path, ids, paths);
        }
    }
}

fn prepare_documents(documents: &mut [serde_json::Value]) {
    let paths: HashSet<String> = documents
        .iter()
        .filter_map(|doc| doc["path"].as_str().map(str::to_owned))
        .collect();
    for document in documents {
        let path = document["path"].as_str().unwrap_or_default().to_owned();
        let root = &mut document["parsed"]["document"];
        let mut ids = HashSet::new();
        collect_rendered_ids(root, &mut ids);
        prepare_references(root, &path, &ids, &paths);
    }
}

/// Experimental single-manual assembly in toctree order.
#[wasm_func]
pub fn assemble(root: &[u8], source_files: &[u8], prelude: &[u8]) -> Result<Vec<u8>, String> {
    let root = std::str::from_utf8(root).map_err(|e| e.to_string())?;
    let prelude = std::str::from_utf8(prelude).map_err(|e| e.to_string())?;
    let mut sources = Sources {
        files: serde_json::from_slice(source_files).map_err(|e| e.to_string())?,
        current: String::new(),
    };
    let mut documents = Vec::new();
    let mut messages = Vec::new();
    if !sources.files.contains_key(root) {
        return Err(format!("Missing root document: {root}"));
    }
    assemble_document(
        root,
        0,
        prelude,
        &mut sources,
        &mut HashSet::new(),
        &mut HashSet::new(),
        &mut documents,
        &mut messages,
    )?;
    prepare_documents(&mut documents);
    let mut assembly = serde_json::Map::new();
    assembly.insert("documents".into(), serde_json::Value::Array(documents));
    assembly.insert("messages".into(), serde_json::json!(messages));
    serde_json::to_vec(&assembly).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepares_links_only_to_rendered_targets() {
        let mut docs = vec![
            serde_json::json!({"path":"a.rst", "parsed":{"document":{
                "type":"document", "attributes":{"ids":["root"]}, "children":[
                    {"type":"section", "attributes":{"ids":["section"]}},
                    {"type":"comment", "children":[{"type":"section", "attributes":{"ids":["hidden"]}}]},
                    {"type":"reference", "attributes":{"refid":"section"}},
                    {"type":"reference", "attributes":{"refid":"root"}},
                    {"type":"reference", "attributes":{"refid":"hidden"}},
                    {"type":"reference", "attributes":{"refuri":"b.rst"}},
                    {"type":"reference", "attributes":{"refuri":"absent.rst"}},
                    {"type":"reference", "attributes":{"refuri":"https://example.com"}}
                ]
            }}}),
            serde_json::json!({"path":"b.rst", "parsed":{"document":{"type":"document"}}}),
        ];
        prepare_documents(&mut docs);
        let children = docs[0]["parsed"]["document"]["children"]
            .as_array()
            .unwrap();
        assert_eq!(children[2]["render_link"]["target"], "node:a.rst:section");
        assert_eq!(children[3]["render_link"]["target"], "node:a.rst:root");
        assert!(children[4].get("render_link").is_none());
        assert_eq!(children[5]["render_link"]["target"], "document:b.rst");
        assert!(children[6].get("render_link").is_none());
        assert_eq!(children[7]["render_link"]["kind"], "external");
        assert_eq!(children[7]["render_link"]["target"], "https://example.com");
    }

    #[test]
    fn assembles_nested_documents_and_reports_cycles() {
        let files = br#"{"index.rst":"Root\n====\n\n.. toctree::\n\n   dir/a\n", "dir/a.rst":"A\n=\n\n.. toctree::\n\n   b\n", "dir/b.rst":"B\n=\n\n.. toctree::\n\n   ../index\n"}"#;
        let output: serde_json::Value =
            serde_json::from_slice(&assemble(b"index.rst", files, b"").unwrap()).unwrap();
        let docs = output["documents"].as_array().unwrap();
        assert_eq!(
            docs.iter()
                .map(|d| d["path"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["index.rst", "dir/a.rst", "dir/b.rst"]
        );
        assert_eq!(docs[2]["depth"], 2);
        assert!(output["messages"].to_string().contains("Circular"));
    }

    #[test]
    fn toctree_resolves_supplied_documents_and_warns_for_missing_ones() {
        let result = parse(
            b".. toctree::\n\n   aaa\n   Custom <aaa.rst>\n   bbb\n",
            br#"{"aaa.rst":"Title\n=====\n"}"#,
        )
        .unwrap();
        let result = String::from_utf8(result).unwrap();
        assert!(!result.contains("nonexisting document 'aaa'"), "{result}");
        assert!(result.contains("aaa.rst"), "{result}");
        assert!(result.contains("Custom"), "{result}");
        assert!(result.contains("nonexisting document 'bbb'"), "{result}");
    }
}
