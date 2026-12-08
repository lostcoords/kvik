/** The CommonJS modules of Node: `require` for an ES module, and the `Module` of each CommonJS file. */
declare module "node:module" {
  /** The `require` of a module file. */
  export interface Require {
    /** The exports of the module `id`: a built-in module, a file, or a package of `node_modules`. */
    (id: string): unknown;
    /** The file of the module `request`, or its built-in name. */
    resolve: ((request: string, options?: { paths?: string[] }) => string) & {
      /** The folders that a bare name is looked up in, or `null` for a built-in name. */
      paths: (request: string) => string[] | null;
    };
    /** The module of the main CommonJS file of the program. */
    main: Module | undefined;
    /** The loaded modules by file. */
    cache: Record<string, Module>;
    /** The loaders of the file extensions. */
    extensions: Record<string, (module: Module, filename: string) => void>;
  }

  /** A CommonJS module, as `module` in its file. */
  export class Module {
    constructor(id?: string, parent?: Module | null);
    id: string;
    path: string;
    filename: string;
    exports: unknown;
    loaded: boolean;
    children: Module[];
    paths: string[];
    parent: Module | null | undefined;
    require: Require;
    static readonly builtinModules: string[];
    static Module: typeof Module;
    static _cache: Record<string, Module>;
    static _extensions: Record<string, (module: Module, filename: string) => void>;
    static wrapper: string[];
    static _nodeModulePaths(from: string): string[];
    static _resolveFilename(
      request: string,
      parent?: Module | null,
      isMain?: boolean,
      options?: { paths?: string[] },
    ): string;
    _compile(source: string, filename: string): void;
    static wrap(source: string): string;
    static isBuiltin(name: string): boolean;
    static createRequire(filename: string | { readonly href: string }): Require;
  }

  /** The names of the modules of Node, without the prefix `node:`. */
  export const builtinModules: string[];
  /** The `require` of the module file `filename`: an absolute path or a `file:` URL. */
  export function createRequire(filename: string | { readonly href: string }): Require;
  /** Whether `name` names a module of Node, with or without the prefix `node:`. */
  export function isBuiltin(name: string): boolean;
  /** The source of a CommonJS file in the module wrapper. */
  export function wrap(source: string): string;
  export default Module;
}

declare module "module" {
  export * from "node:module";
  export { default } from "node:module";
}
