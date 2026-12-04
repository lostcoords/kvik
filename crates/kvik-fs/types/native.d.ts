// The native module of `kvik:fs`: the file operations of crates/kvik-fs/src/fs.rs. A tuple argument crosses as JSON, so
// an `undefined` item reaches Rust as `null`, and an optional item can take `undefined`.

declare module "kvik:internal/fs/native" {
  import type { Operation } from "kvik:internal/native";

  /** The kind of a path, without a follow of a symbolic link for `isSymlink`. */
  export interface Kind {
    readonly isFile: boolean;
    readonly isDirectory: boolean;
    readonly isSymlink: boolean;
  }

  /**
   * The file operations of `kvik:fs`. A relative path needs the absolute `folder`; a bad path throws a `TypeError`. A
   * failure rejects with `{ code, message, path, destination }`, and a stop with `{ cancelled: true }`.
   */
  export function fsReadFile(
    path: string,
    folder: string | undefined,
    position: number,
    length: number | undefined,
  ): Operation<Uint8Array>;

  export function fsReadTextFile(path: string, folder: string | undefined, fatal: boolean): Operation<string>;

  /** `atomic` comes only with `create`. */
  export function fsWriteFile(
    path: string,
    folder: string | undefined,
    data: Uint8Array | string,
    placement: "replace" | "append" | "atomic",
    creation: "create" | "existing" | "new",
    mode: number | undefined,
  ): Operation<undefined>;

  export function fsReadDir(path: string, folder: string | undefined): Operation<(Kind & { readonly name: string })[]>;

  export function fsStat(
    path: string,
    folder: string | undefined,
    follow: boolean,
  ): Operation<Kind & { readonly size: number; readonly mtime: number | undefined }>;

  export function fsMkdir(
    path: string,
    folder: string | undefined,
    recursive: boolean,
    mode: number | undefined,
  ): Operation<undefined>;

  export function fsRemove(
    path: string,
    folder: string | undefined,
    recursive: boolean,
    force: boolean,
  ): Operation<undefined>;

  export function fsRename(source: string, destination: string, folder: string | undefined): Operation<undefined>;
}
