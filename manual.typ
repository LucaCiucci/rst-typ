// Experimental single-PDF rendering. Build the WASM plugin first with `just build`.
#let plugin = plugin("target/wasm32-unknown-unknown/release/rst_typ.wasm")
#let sources = {
  let files = (:)
  for path in yaml("sources.yaml").slice(0) {
    files.insert(path, read("manual-src/" + path))
  }
  files
}
#let image-files = (:)
#for path in yaml("images.yaml") { image-files.insert(path, true) }
#let manual = json(plugin.assemble(
  bytes("index.rst"),
  bytes(json.encode(sources)),
  read("manual-src/macros.rst", encoding: none),
))

#metadata((documents: manual.documents.len(), messages: manual.messages, diagnostics: manual.documents.map(doc => (path: doc.path, count: doc.parsed.diagnostics.len())).filter(d => d.count > 0))) <assembly-summary>

#set document(title: "ECLAIR User's Manual")
#let diagnostics = manual.documents.map(doc => doc.parsed.diagnostics).flatten()
#let diagnostic-count = diagnostics.len()
#let error-count = diagnostics.filter(d => d.type == "ERROR").len()
#let warning-count = diagnostics.filter(d => d.type == "WARNING").len()
#block(fill: luma(240), inset: 10pt, width: 100%)[
  *Experimental output:* #manual.documents.len() documents assembled;
  #diagnostic-count parser diagnostics (#error-count errors, #warning-count warnings). Some content and links may be missing.
  #for message in manual.messages { [#parbreak()#message] }
]

#outline(title: [Contents], depth: 3)
#pagebreak()

// Unknown nodes retain their children so that this experiment can expose the
// whole document even before all reStructuredText node types have a rule.
#let source-path(doc-path, uri) = {
  let parts = doc-path.split("/")
  let _ = parts.pop()
  if uri.starts-with("/") { parts = () }
  for part in uri.split("/") {
    if part == ".." { if parts.len() > 0 { let _ = parts.pop() } }
    else if part != "" and part != "." { parts.push(part) }
  }
  parts.join("/")
}

#let render(node, doc-path: "", level: 1) = {
  let kind = node.type
  let attrs = node.at("attributes", default: (:))
  let children = node.at("children", default: ())
  let contents = () => children.map(child => render(child, doc-path: doc-path, level: level)).join()
  let anchors = if kind == "target" { [] } else {
    attrs.at("ids", default: ()).map(id => [#box()#label("node:" + doc-path + ":" + id)]).join()
  }
  let body = if "system-messages" in attrs.at("classes", default: ()) {
    []
  } else if attrs.at("toctree", default: false) {
    [] // The outline replaces toctree lists; documents are rendered below.
  } else if kind in ("comment", "docinfo", "substitution_definition", "target", "system_message") {
    []
  } else if kind == "#text" {
    node.text
  } else if kind == "section" {
    children.map(child => render(child, doc-path: doc-path, level: level + 1)).join()
  } else if kind == "title" {
    heading(level: calc.max(1, level - 1), contents())
  } else if kind == "paragraph" {
    [#contents()#parbreak()]
  } else if kind == "bullet_list" {
    list(..children.map(child => render(child, doc-path: doc-path, level: level)))
  } else if kind == "enumerated_list" {
    enum(..children.map(child => render(child, doc-path: doc-path, level: level)))
  } else if kind == "list_item" {
    // List items are passed as content so this works for lists and enums.
    contents()
  } else if kind == "image" {
    let path = source-path(doc-path, attrs.at("uri", default: ""))
    if path in image-files {
      let scale = attrs.at("scale", default: 100)
      align(center, image("manual-src/" + path, width: calc.min(scale, 100) * 1%))
    } else {
      text(fill: red, [Missing image: #path])
    }
  } else if kind == "table" {
    for child in children {
      if child.type == "title" { [#strong(child.children.map(c => render(c, doc-path: doc-path, level: level)).join())#parbreak()] }
      else { render(child, doc-path: doc-path, level: level) }
    }
  } else if kind == "tgroup" {
    let cells = ()
    for group in children {
      if group.type in ("thead", "tbody") {
        for row in group.at("children", default: ()) {
          for entry in row.at("children", default: ()) {
            let entry-attrs = entry.at("attributes", default: (:))
            let cell = render(entry, doc-path: doc-path, level: level)
            if group.type == "thead" { cell = strong(cell) }
            cells.push(table.cell(
              colspan: entry-attrs.at("morecols", default: 0) + 1,
              rowspan: entry-attrs.at("morerows", default: 0) + 1,
              cell,
            ))
          }
        }
      }
    }
    table(columns: attrs.at("cols", default: 1), inset: 5pt, ..cells)
  } else if kind == "literal_block" {
    raw(children.map(child => child.at("text", default: "")).join("" ), block: true)
  } else if kind in ("literal", "title_reference") {
    raw(children.map(child => child.at("text", default: "")).join(""))
  } else if kind == "emphasis" {
    emph(contents())
  } else if kind == "strong" {
    strong(contents())
  } else if kind == "reference" {
    let destination = node.at("render_link", default: none)
    if destination == none { contents() }
    else if destination.kind == "external" { link(destination.target, contents()) }
    else { link(label(destination.target), contents()) }
  } else {
    contents()
  }
  anchors + body
}

#for doc in manual.documents {
  if doc.depth > 0 { pagebreak() }
  // Stable document anchors will allow links to be connected in a later pass.
  [#box()#label("document:" + doc.path)]
  for id in doc.parsed.document.at("attributes", default: (:)).at("ids", default: ()) { [#box()#label("node:" + doc.path + ":" + id)] }
  doc.parsed.document.children.map(child => render(child, doc-path: doc.path, level: doc.depth + 1)).join()
}
