// dng-code shared extension host for VS Code JavaScript extensions (runs on the machine's Node.js).
// Protocol: JSON-RPC 2.0, one message per line on stdio; every message carries "ext" (extension id).
// dng-code -> host: load {ext, main, path, workspace, config}, executeCommand {ext, command, args, editor},
//                   didOpen / didSave / didChangeActive {editor}, deactivate {ext}
// host -> dng-code: registerCommand, showMessage, setStatusBar, clearStatusBar, output, applyEdit, openFile
'use strict';
const readline = require('readline');
const Module = require('module');
const path = require('path');

// Paths compare case-insensitively on Windows, after resolving "..".
const norm = (p) => (process.platform === 'win32' ? path.resolve(p).toLowerCase() : path.resolve(p));
const send = (m) => process.stdout.write(JSON.stringify(m) + '\n');
const notify = (ext, method, params) => send({ jsonrpc: '2.0', ext, method, params });
const reply = (id, ext, result, error) =>
  id !== undefined && send(error ? { jsonrpc: '2.0', ext, id, error: { code: -32000, message: String(error) } } : { jsonrpc: '2.0', ext, id, result: result ?? null });

const exts = new Map(); // id -> { dir, module, context, api }
const commands = new Map(); // command -> { ext, fn, thisArg }
let editor = null; // latest editor snapshot {path, languageId, text}
let workspaceRoot = '';
let configuration = {};
let seq = 0;

class Disposable {
  constructor(fn) { this._fn = fn; }
  dispose() { if (this._fn) { this._fn(); this._fn = null; } }
  static from(...ds) { return new Disposable(() => ds.forEach((d) => d && d.dispose && d.dispose())); }
}
class EventEmitter {
  constructor() { this._l = new Set(); this.event = (fn, thisArg) => { const h = (e) => fn.call(thisArg, e); this._l.add(h); return new Disposable(() => this._l.delete(h)); }; }
  fire(e) { for (const h of [...this._l]) { try { h(e); } catch (err) { console.error(err); } } }
  dispose() { this._l.clear(); }
}
class Position { constructor(line, character) { this.line = line; this.character = character; } }
class Range { constructor(a, b, c, d) { this.start = a instanceof Position ? a : new Position(a, b); this.end = a instanceof Position ? b : new Position(c, d); } }
class Selection extends Range { get active() { return this.end; } get anchor() { return this.start; } }
const Uri = {
  file: (p) => ({ scheme: 'file', fsPath: p, path: p.replace(/\\/g, '/'), toString: () => 'file:///' + p.replace(/\\/g, '/') }),
  parse: (s) => { const p = decodeURIComponent(String(s).replace(/^file:\/\/\/?/, '')); return Uri.file(p); },
  joinPath: (u, ...parts) => Uri.file(path.join(u.fsPath, ...parts)),
};

const events = { open: new EventEmitter(), save: new EventEmitter(), change: new EventEmitter(), active: new EventEmitter(), config: new EventEmitter() };

function documentOf(e) {
  const text = e.text || '';
  const lines = text.split('\n');
  return {
    uri: Uri.file(e.path), fileName: e.path, languageId: e.languageId, isUntitled: !e.path, isDirty: false, version: 1,
    lineCount: lines.length, eol: 1,
    getText: (r) => (r ? lines.slice(r.start.line, r.end.line + 1).join('\n') : text),
    lineAt: (n) => { const l = typeof n === 'number' ? n : n.line; return { lineNumber: l, text: lines[l] || '', isEmptyOrWhitespace: !(lines[l] || '').trim() }; },
    save: () => Promise.resolve(true),
  };
}

function editorFor(ext) {
  if (!editor || !editor.path) return undefined;
  const sel = new Selection(new Position(0, 0), new Position(0, 0));
  return {
    document: documentOf(editor), selection: sel, selections: [sel],
    edit: (cb) => {
      const b = {
        insert: (_p, t) => notify(ext, 'applyEdit', { insert: String(t) }),
        replace: (_r, t) => notify(ext, 'applyEdit', { insert: String(t) }),
        delete: () => {},
      };
      cb(b);
      return Promise.resolve(true);
    },
    insertSnippet: (s) => { notify(ext, 'applyEdit', { insert: String(s.value ?? s) }); return Promise.resolve(true); },
  };
}

// Anything not implemented returns a harmless no-op (logged once) instead of crashing the extension.
const warned = new Set();
function stub(ext, name) {
  return new Proxy(function () {}, {
    get: (_t, k) => (k === 'then' ? undefined : stub(ext, `${name}.${String(k)}`)),
    apply: () => {
      if (!warned.has(name)) { warned.add(name); notify(ext, 'output', { text: `API chưa hỗ trợ: vscode.${name}` }); }
      return new Disposable();
    },
  });
}
function withStubs(ext, obj, name) {
  return new Proxy(obj, { get: (t, k) => (k in t ? t[k] : typeof k === 'symbol' ? undefined : stub(ext, `${name}.${String(k)}`)) });
}

function makeApi(ext) {
  const message = (level) => (m, ...items) => { notify(ext, 'showMessage', { level, message: String(m) }); return Promise.resolve(undefined); };
  const api = {
    version: '1.95.0',
    Disposable, EventEmitter, Position, Range, Selection, Uri,
    StatusBarAlignment: { Left: 1, Right: 2 },
    ViewColumn: { Active: -1, One: 1, Two: 2 },
    ConfigurationTarget: { Global: 1, Workspace: 2, WorkspaceFolder: 3 },
    commands: withStubs(ext, {
      registerCommand: (id, fn, thisArg) => {
        commands.set(id, { ext, fn, thisArg });
        notify(ext, 'registerCommand', { command: id, title: id });
        return new Disposable(() => commands.delete(id));
      },
      registerTextEditorCommand: (id, fn) => api.commands.registerCommand(id, (...a) => fn(editorFor(ext), {}, ...a)),
      executeCommand: async (id, ...args) => { const c = commands.get(id); return c ? c.fn.apply(c.thisArg, args) : undefined; },
      getCommands: async () => [...commands.keys()],
    }, 'commands'),
    window: withStubs(ext, {
      showInformationMessage: message('info'),
      showWarningMessage: message('warning'),
      showErrorMessage: message('error'),
      createOutputChannel: (name) => ({
        name, append: (t) => notify(ext, 'output', { text: String(t) }), appendLine: (t) => notify(ext, 'output', { text: String(t) }),
        replace: () => {}, clear: () => {}, show: () => {}, hide: () => {}, dispose: () => {},
        info: (t) => notify(ext, 'output', { text: String(t) }), warn: (t) => notify(ext, 'output', { text: String(t) }), error: (t) => notify(ext, 'output', { text: String(t) }),
      }),
      createStatusBarItem: () => {
        const id = `sb${++seq}`;
        const item = {
          id, text: '', tooltip: '', command: undefined, alignment: 1, priority: 0,
          show: () => notify(ext, 'setStatusBar', { id, text: String(item.text), tooltip: String(item.tooltip || ''), command: typeof item.command === 'string' ? item.command : (item.command && item.command.command) || '' }),
          hide: () => notify(ext, 'clearStatusBar', { id }),
          dispose: () => item.hide(),
        };
        return item;
      },
      get activeTextEditor() { return editorFor(ext); },
      get visibleTextEditors() { const e = editorFor(ext); return e ? [e] : []; },
      onDidChangeActiveTextEditor: events.active.event,
      showTextDocument: async (doc) => { notify(ext, 'openFile', { path: doc.fsPath || doc.fileName || (doc.uri && doc.uri.fsPath), line: 0 }); return editorFor(ext); },
      withProgress: async (_o, task) => task({ report: () => {} }, { isCancellationRequested: false, onCancellationRequested: () => new Disposable() }),
    }, 'window'),
    workspace: withStubs(ext, {
      get rootPath() { return workspaceRoot; },
      get workspaceFolders() { return workspaceRoot ? [{ uri: Uri.file(workspaceRoot), name: path.basename(workspaceRoot), index: 0 }] : undefined; },
      getConfiguration: (section) => ({
        get: (key, def) => { const k = section ? `${section}.${key}` : key; return k in configuration ? configuration[k] : def; },
        has: (key) => (section ? `${section}.${key}` : key) in configuration,
        update: async () => {},
        inspect: () => undefined,
      }),
      onDidOpenTextDocument: events.open.event,
      onDidSaveTextDocument: events.save.event,
      onDidChangeConfiguration: events.config.event,
      onDidChangeTextDocument: () => new Disposable(),
      get textDocuments() { return editor && editor.path ? [documentOf(editor)] : []; },
      openTextDocument: async (p) => documentOf({ path: p.fsPath || p, languageId: '', text: require('fs').readFileSync(p.fsPath || p, 'utf8') }),
    }, 'workspace'),
    env: withStubs(ext, { language: 'vi', appName: 'dng-code', clipboard: { readText: async () => '', writeText: async () => {} }, openExternal: async () => true }, 'env'),
    languages: withStubs(ext, {}, 'languages'),
    extensions: withStubs(ext, { getExtension: () => undefined, all: [] }, 'extensions'),
  };
  return withStubs(ext, api, '');
}

// `require('vscode')` resolves to the API of the extension doing the require.
const originalLoad = Module._load;
Module._load = function (request, parent, isMain) {
  if (request === 'vscode') {
    const file = norm((parent && parent.filename) || '');
    for (const [id, e] of exts) if (file.startsWith(norm(e.dir) + path.sep)) return e.api;
    return makeApi('unknown');
  }
  return originalLoad.apply(this, arguments);
};

function memento() {
  const m = new Map();
  return { get: (k, d) => (m.has(k) ? m.get(k) : d), update: async (k, v) => { m.set(k, v); }, keys: () => [...m.keys()], setKeysForSync: () => {} };
}

async function load(id, p) {
  const dir = path.resolve(p.path);
  const e = { dir, api: makeApi(id), module: null, context: null };
  exts.set(id, e);
  e.context = {
    subscriptions: [], extensionPath: dir, extensionUri: Uri.file(dir), storagePath: undefined, globalStoragePath: dir,
    globalState: memento(), workspaceState: memento(), secrets: { get: async () => undefined, store: async () => {}, delete: async () => {} },
    asAbsolutePath: (rel) => path.join(dir, rel), extensionMode: 1, environmentVariableCollection: { replace() {}, append() {}, prepend() {}, clear() {} },
  };
  e.module = require(path.resolve(p.main));
  if (typeof e.module.activate === 'function') await e.module.activate(e.context);
}

function setEditor(p) { if (p && p.editor) editor = p.editor; }

readline.createInterface({ input: process.stdin }).on('line', async (line) => {
  let m;
  try { m = JSON.parse(line); } catch { return; }
  const p = m.params || {};
  const ext = p.ext || m.ext;
  try {
    switch (m.method) {
      case 'load':
        workspaceRoot = p.workspace || workspaceRoot;
        configuration = p.config || configuration;
        setEditor(p);
        await load(ext, p);
        return reply(m.id, ext, {});
      case 'executeCommand': {
        setEditor(p);
        const c = commands.get(p.command);
        if (!c) return reply(m.id, ext, null, `command not found: ${p.command}`);
        const r = await c.fn.apply(c.thisArg, p.args || []);
        return reply(m.id, c.ext, r === undefined ? null : JSON.parse(JSON.stringify(r ?? null)));
      }
      case 'didOpen': setEditor(p); events.open.fire(documentOf(editor)); return;
      case 'didSave': setEditor(p); events.save.fire(documentOf(editor)); return;
      case 'didChange': setEditor(p); events.change.fire(documentOf(editor)); return;
      case 'didChangeActive': setEditor(p); events.active.fire(editorFor(ext || 'host')); return;
      case 'deactivate': {
        const e = exts.get(ext);
        if (e) {
          for (const d of e.context.subscriptions) { try { d.dispose(); } catch {} }
          if (e.module && typeof e.module.deactivate === 'function') await e.module.deactivate();
          exts.delete(ext);
        }
        return reply(m.id, ext, {});
      }
      default: return reply(m.id, ext, {});
    }
  } catch (err) {
    notify(ext, 'output', { text: `Lỗi: ${err && err.stack ? err.stack : err}` });
    reply(m.id, ext, null, err && err.message ? err.message : err);
  }
});
// Extensions' console output goes to stderr so stdout stays pure protocol.
console.log = (...a) => process.stderr.write(a.map(String).join(' ') + '\n');
console.info = console.log;
