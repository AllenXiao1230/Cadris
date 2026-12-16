import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import ts from "typescript";

const read = path => readFileSync(path, "utf8");
function* files(root, pattern) {
  for (const item of readdirSync(root, { withFileTypes: true })) {
    const path = join(root, item.name);
    if (item.isDirectory()) yield* files(path, pattern);
    else if (item.isFile() && pattern.test(item.name)) yield path;
  }
}

const rust = read("src-tauri/src/lib.rs");
const block = rust.match(/tauri::generate_handler!\s*\[([\s\S]*?)\]/)?.[1];
if (!block) throw Error("Cannot locate generate_handler! in src-tauri/src/lib.rs");
const registered = new Set();
for (const line of block.replace(/\/\/.*/g, "").split(",")) {
  if (!line.trim()) continue;
  const name = line.trim().match(/^commands::\w+::(\w+)$/)?.[1];
  if (!name || registered.has(name)) throw Error("Review handler: " + line.trim());
  registered.add(name);
}

const invoked = new Set(), listeners = new Set(), events = new Set();
for (const path of files("src", /\.tsx?$/)) {
  if (/\.test\.tsx?$/.test(path)) continue;
  const source = ts.createSourceFile(path, read(path), ts.ScriptTarget.Latest);
  function visit(node) {
    if (ts.isCallExpression(node) && ts.isIdentifier(node.expression)) {
      const fn = node.expression.text;
      if (fn === "invoke" || fn === "listen") {
        const arg = node.arguments[0];
        if (!arg || !ts.isStringLiteralLike(arg)) throw Error("Inspect dynamic " + fn + " in " + path);
        if (fn === "invoke") invoked.add(arg.text);
        else if (arg.text.startsWith("cadris://")) listeners.add(arg.text);
      }
    }
    ts.forEachChild(node, visit);
  }
  visit(source);
}
for (const path of files("src-tauri/src", /\.rs$/)) {
  for (const [, name] of read(path).matchAll(/"(cadris:\/\/[\w/-]+)"/g)) events.add(name);
}

function compare(label, backend, frontend) {
  console.log(label, { rust: backend.size, frontend: frontend.size });
  if (!backend.size || !frontend.size) throw Error("Empty scan: " + label);
  for (const [side, left, right] of [["Rust", backend, frontend], ["TS", frontend, backend]]) {
    const extra = [...left].filter(key => !right.has(key));
    if (extra.length) {
      console.error(side + " only:", extra.sort().join(", "));
      process.exitCode = 1;
    }
  }
}
compare("Command names", registered, invoked);
compare("Event literals", events, listeners);
const docs = read("docs/architecture.md");
const missing = [...registered].filter(key => !new RegExp("\\b" + key + "\\b").test(docs));
console.log("Not named in architecture.md (" + missing.length + "):", missing.sort().join(", "));
