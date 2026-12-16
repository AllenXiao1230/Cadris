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

const snakeToCamel = s => s.replace(/_([a-z0-9])/g, (_, ch) => ch.toUpperCase());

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

// Parse Rust #[tauri::command] parameter names (excluding Tauri-injected State/AppHandle/Window/WebviewWindow).
const rustParams = new Map();
const INJECTED_TYPES = /\b(State|AppHandle|Window|WebviewWindow|Runtime)\b/;
for (const path of files("src-tauri/src/commands", /\.rs$/)) {
  const src = read(path);
  const re = /#\[tauri::command[^\]]*\]\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)\s*\(([\s\S]*?)\)\s*(?:->|\{)/g;
  for (const [, fnName, rawParams] of src.matchAll(re)) {
    const params = new Set();
    let depth = 0, current = "";
    for (const ch of rawParams) {
      if (ch === "<" || ch === "(" || ch === "[" || ch === "{") depth++;
      else if (ch === ">" || ch === ")" || ch === "]" || ch === "}") depth--;
      if (ch === "," && depth === 0) {
        if (current.trim()) {
          const [rawName, rawType = ""] = current.split(/:(.+)/);
          const cleanName = rawName.trim().replace(/^mut\s+/, "");
          if (cleanName && !INJECTED_TYPES.test(rawType)) params.add(snakeToCamel(cleanName));
        }
        current = "";
      } else {
        current += ch;
      }
    }
    if (current.trim()) {
      const [rawName, rawType = ""] = current.split(/:(.+)/);
      const cleanName = rawName.trim().replace(/^mut\s+/, "");
      if (cleanName && !INJECTED_TYPES.test(rawType)) params.add(snakeToCamel(cleanName));
    }
    rustParams.set(fnName, params);
  }
}

const invoked = new Set(), listeners = new Set(), events = new Set();
const tsInvokeParams = new Map();
for (const path of files("src", /\.tsx?$/)) {
  if (/\.test\.tsx?$/.test(path)) continue;
  const source = ts.createSourceFile(path, read(path), ts.ScriptTarget.Latest);
  function visit(node) {
    if (ts.isCallExpression(node) && ts.isIdentifier(node.expression)) {
      const fn = node.expression.text;
      if (fn === "invoke" || fn === "listen") {
        const arg = node.arguments[0];
        if (!arg || !ts.isStringLiteralLike(arg)) throw Error("Inspect dynamic " + fn + " in " + path);
        if (fn === "invoke") {
          invoked.add(arg.text);
          const payload = node.arguments[1];
          if (payload && ts.isObjectLiteralExpression(payload)) {
            const keys = tsInvokeParams.get(arg.text) ?? new Set();
            for (const prop of payload.properties) {
              if (ts.isPropertyAssignment(prop) || ts.isShorthandPropertyAssignment(prop)) {
                const propName = prop.name.getText(source).replace(/^['"]|['"]$/g, "");
                keys.add(propName);
              }
            }
            tsInvokeParams.set(arg.text, keys);
          } else if (!payload && !tsInvokeParams.has(arg.text)) {
            tsInvokeParams.set(arg.text, new Set());
          }
        } else if (arg.text.startsWith("cadris://")) {
          listeners.add(arg.text);
        }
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

// Verify TS invoke payload keys are valid Rust command parameters.
let paramChecked = 0;
for (const [cmd, tsKeys] of tsInvokeParams.entries()) {
  const rKeys = rustParams.get(cmd);
  if (!rKeys) continue;
  paramChecked++;
  const unknown = [...tsKeys].filter(k => !rKeys.has(k));
  if (unknown.length) {
    console.error(`Unknown TS payload keys for ${cmd}:`, unknown.join(", "), "expected subset of", [...rKeys].join(", "));
    process.exitCode = 1;
  }
}
console.log("Command parameter contracts checked:", paramChecked);

const docs = read("docs/architecture.md");
const missing = [...registered].filter(key => !new RegExp("\\b" + key + "\\b").test(docs));
console.log("Not named in architecture.md (" + missing.length + "):", missing.sort().join(", "));
