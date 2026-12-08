/** The code of `node:module`: the CommonJS `Module` of Node, `createRequire`, `builtinModules`, and `isBuiltin`. */

import { Module } from "kvik:internal/commonjs";

export const builtinModules = Module.builtinModules;
export const createRequire = Module.createRequire;
export const isBuiltin = Module.isBuiltin;
export const wrap = Module.wrap;
export { Module };
export default Module;
