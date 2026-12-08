/**
 * The CommonJS loader of Node: the module wrapper, `require` with its cache, JSON files, and `require` of an ES
 * module. The module of a CommonJS file that an ES module imports calls `load`.
 */

import {
  builtinNames,
  compileCommonJs,
  detectModule,
  importSync,
  moduleFormat,
  readModule,
  resolveModule,
} from "kvik:internal/native";

/** The `require` of a module. */
export interface Require {
  (id: string): unknown;
  resolve: ((request: string, options?: { paths?: string[] }) => string) & {
    paths: (request: string) => string[] | null;
  };
  main: Module | undefined;
  cache: Record<string, Module>;
  extensions: Record<string, (module: Module, filename: string) => void>;
}

/** The modules by their file, as `require.cache`. */
const cache: Record<string, Module> = Object.create(null);

/** The loaders of the file extensions, as `require.extensions`. */
const extensions: Record<string, (module: Module, filename: string) => void> = Object.create(null);

let mainModule: Module | undefined;
let builtinList: string[] | undefined;

/** A CommonJS module, as `module` in its file. */
export class Module {
  id: string;
  path: string;
  filename: string;
  exports: unknown = {};
  loaded = false;
  children: Module[] = [];
  paths: string[];
  parent: Module | null | undefined;
  require: Require;

  /**
   * @param id The id of the module: its file.
   * @param parent The module that required it first.
   */
  constructor(id = "", parent?: Module | null) {
    this.id = id;
    this.filename = id;
    this.path = dirname(id);
    this.paths = nodeModulePaths(this.path);
    this.parent = parent;
    this.require = makeRequire(this);
    parent?.children.push(this);
  }

  /** The names of the modules of Node, without the prefix `node:`. */
  static get builtinModules(): string[] {
    builtinList ??= builtinNames();
    return builtinList;
  }

  static Module = Module;
  static _cache = cache;
  static _extensions = extensions;
  static wrapper = ["(function (exports, require, module, __filename, __dirname) { ", "\n});"];

  /**
   * The source of a module file in the wrapper, which `_compile` runs.
   *
   * @param source The source of the file.
   */
  static wrap(source: string): string {
    return Module.wrapper[0] + source + Module.wrapper[1];
  }

  /**
   * Whether `name` is the name of a built-in module, with or without the prefix `node:`.
   *
   * @param name The name.
   */
  static isBuiltin(name: string): boolean {
    return Module.builtinModules.includes(name.startsWith("node:") ? name.slice(5) : name);
  }

  /**
   * The `require` of the module file `filename`: a path or a `file:` URL.
   *
   * @param filename The file of the module that requires.
   */
  static createRequire(filename: string | { readonly href: string }): Require {
    let path = typeof filename === "string" ? filename : filename.href;
    if (path.startsWith("file://")) path = decodeURIComponent(path.slice(7).replace(/[?#].*/, ""));
    else if (!path.startsWith("/")) {
      throw coded(
        TypeError,
        "ERR_INVALID_ARG_VALUE",
        `The argument 'filename' must be a file URL object, file URL string, or absolute path string. Received ${JSON.stringify(path)}`,
      );
    }
    return makeRequire(new Module(path.endsWith("/") ? `${path}noop.js` : path, null));
  }

  /**
   * The folders `node_modules` that a module in `from` looks in, from the nearest one.
   *
   * @param from The folder of the module.
   */
  static _nodeModulePaths(from: string): string[] {
    return nodeModulePaths(from);
  }

  /**
   * The file of the module `request` from `parent`, or its built-in name.
   *
   * @param request The name in `require`.
   * @param parent The module that requires.
   */
  static _resolveFilename(request: string, parent?: Module | null, _isMain?: boolean, options?: { paths?: string[] }) {
    return resolveFilename(request, parent ?? undefined, options);
  }

  /**
   * Run the source of the module file `filename` in the wrapper.
   *
   * @param source The source.
   * @param filename The file of the module.
   */
  _compile(source: string, filename: string): void {
    let wrapper: ReturnType<typeof compileCommonJs>;
    try {
      wrapper = compileCommonJs(Module.wrap(source.startsWith("#!") ? `//${source.slice(2)}` : source), filename);
    } catch (error) {
      if (error instanceof SyntaxError && moduleFormat(filename) === "detect" && detectModule(source)) {
        this.exports = requireModule(filename);
        return;
      }
      throw error;
    }
    wrapper.call(this.exports, this.exports, this.require, this, filename, this.path);
  }
}

extensions[".js"] = (module, filename) => {
  if (moduleFormat(filename) === "module") module.exports = requireModule(filename);
  else module._compile(readModule(filename), filename);
};
extensions[".json"] = (module, filename) => {
  try {
    module.exports = JSON.parse(readModule(filename));
  } catch (error) {
    if (error instanceof Error) error.message = `${filename}: ${error.message}`;
    throw error;
  }
};
extensions[".node"] = (_module, filename) => {
  throw coded(Error, "ERR_DLOPEN_FAILED", `kvik cannot load the native addon ${filename}`);
};

/**
 * The exports of `request` for `parent`, which loads a file once, as `Module._load`.
 *
 * @param request The name in `require`, or the file of a CommonJS module that an ES module imports.
 * @param parent The module that requires.
 * @param isMain Whether the file is the main module of the program.
 */
export function load(request: string, parent: Module | undefined, isMain: boolean): unknown {
  const filename = resolveFilename(request, parent);
  if (!filename.startsWith("/")) return requireBuiltin(filename.startsWith("node:") ? filename : `node:${filename}`);
  const cached = cache[filename];
  if (cached !== undefined && !cached.loaded && moduleFormat(filename) === "module") return requireModule(filename);
  if (cached !== undefined) {
    if (parent !== undefined && !parent.children.includes(cached)) parent.children.push(cached);
    return cached.exports;
  }

  const module = new Module(filename, parent);
  if (isMain) {
    mainModule = module;
    module.id = ".";
  }
  cache[filename] = module;
  try {
    const extension = filename.slice(filename.lastIndexOf("/")).match(/\.[^.]*$/)?.[0] ?? "";
    (extensions[extension] ?? (extensions[".js"] as (module: Module, filename: string) => void))(module, filename);
  } catch (error) {
    delete cache[filename];
    parent?.children.splice(parent.children.indexOf(module), 1);
    throw error;
  }
  module.loaded = true;
  return module.exports;
}

/** A `require` for `module`. */
function makeRequire(module: Module): Require {
  const require = ((id: string) => load(id, module, false)) as Require;
  const resolve = (request: string, options?: { paths?: string[] }) => resolveFilename(request, module, options);
  resolve.paths = (request: string) => {
    if (Module.isBuiltin(request)) return null;
    return request.startsWith("./") || request.startsWith("../") ? [module.path] : nodeModulePaths(module.path);
  };
  require.resolve = resolve;
  Object.defineProperty(require, "main", { get: () => mainModule, enumerable: true });
  require.cache = cache;
  require.extensions = extensions;
  return require;
}

/** The file of `request` for `parent`, or the name of a built-in module as written, as `Module._resolveFilename`. */
function resolveFilename(request: string, parent: Module | undefined, options?: { paths?: string[] }): string {
  if (Module.isBuiltin(request)) return request;
  const from = options?.paths?.map((path) => `${path}/noop.js`) ?? [parent?.filename || `${cwd()}/noop.js`];
  for (const base of from) {
    const found = resolveModule(request, base);
    if (found !== undefined) return found;
  }
  const stack: string[] = [];
  for (let module = parent; module?.filename; module = module.parent ?? undefined) stack.push(module.filename);
  const lines = stack.length === 0 ? "" : `\nRequire stack:\n- ${stack.join("\n- ")}`;
  const error = coded(Error, "MODULE_NOT_FOUND", `Cannot find module '${request}'${lines}`);
  throw Object.assign(error, { requireStack: stack });
}

/** The exports of the built-in module `name`, as `require` gives them: its default export. */
function requireBuiltin(name: string): unknown {
  const namespace = importSync(name);
  return "default" in namespace ? namespace.default : namespace;
}

/**
 * The namespace of the ES module `filename`, as `require` gives it: its export `module.exports`, or with
 * `__esModule` when it has a default export.
 */
function requireModule(filename: string): unknown {
  const namespace = importSync(filename);
  if ("module.exports" in namespace) return namespace["module.exports"];
  if (!("default" in namespace) || "__esModule" in namespace) return namespace;

  const facade = Object.create(null);
  Object.defineProperty(facade, "__esModule", { value: true, enumerable: true });
  for (const key of Object.keys(namespace)) {
    Object.defineProperty(facade, key, { get: () => namespace[key], enumerable: true });
  }
  Object.defineProperty(facade, Symbol.toStringTag, { value: "Module" });
  return Object.preventExtensions(facade);
}

/** The folders `node_modules` that a module in `from` looks in, as Node lists them. */
function nodeModulePaths(from: string): string[] {
  const parts = from.split("/").filter((part) => part !== "");
  const paths: string[] = [];
  for (let end = parts.length; end > 0; end--) {
    if (parts[end - 1] !== "node_modules") paths.push(`/${parts.slice(0, end).join("/")}/node_modules`);
  }
  paths.push("/node_modules");
  return paths;
}

/** The folder of `path`. */
function dirname(path: string): string {
  const end = path.lastIndexOf("/");
  return end <= 0 ? (end === 0 ? "/" : ".") : path.slice(0, end);
}

/** The working folder. */
function cwd(): string {
  return (globalThis as { process?: { cwd: () => string } }).process?.cwd() ?? "/";
}

/** An error of `Class` with the `code` of Node. */
function coded<T extends Error>(Class: new (message: string) => T, code: string, message: string): T {
  return Object.assign(new Class(message), { code });
}
