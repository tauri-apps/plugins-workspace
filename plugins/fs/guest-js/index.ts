// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

/**
 * Access the file system.
 *
 * ## iOS security-scoped resources
 *
 * On iOS, the `fs` plugin automatically manages access to security-scoped resources when a file URL is accessed.
 * This is required for files outside the app's sandbox (e.g., from file picker).
 *
 * @example
 * ```typescript
 * import { open } from '@tauri-apps/plugin-fs';
 *
 * const file = await open('file:///path/to/file.txt');
 * await file.close();
 * ```
 *
 * ## Security
 *
 * This module prevents path traversal, not allowing parent directory accessors to be used
 * (i.e. "/usr/path/to/../file" or "../path/to/file" paths are not allowed).
 * Paths accessed with this API must be either relative to one of the {@link BaseDirectory | base directories}
 * or created with the {@link https://v2.tauri.app/reference/javascript/api/namespacepath/ | path API}.
 *
 * The API has a scope configuration that forces you to restrict the paths that can be accessed using glob patterns.
 *
 * The scope configuration is an array of glob patterns describing file/directory paths that are allowed.
 * For instance, this scope configuration allows **all** enabled `fs` APIs to (only) access files in the
 * *databases* directory of the {@link https://v2.tauri.app/reference/javascript/api/namespacepath/#appdatadir | `$APPDATA` directory}:
 * ```json
 * {
 *   "permissions": [
 *     {
 *       "identifier": "fs:scope",
 *       "allow": [{ "path": "$APPDATA/databases/*" }]
 *     }
 *   ]
 * }
 * ```
 *
 * Scopes can also be applied to specific `fs` APIs by using the API's identifier instead of `fs:scope`:
 * ```json
 * {
 *   "permissions": [
 *     {
 *       "identifier": "fs:allow-exists",
 *       "allow": [{ "path": "$APPDATA/databases/*" }]
 *     }
 *   ]
 * }
 * ```
 *
 * Notice the use of the `$APPDATA` variable. The value is injected at runtime, resolving to the {@link https://v2.tauri.app/reference/javascript/api/namespacepath/#appdatadir | app data directory}.
 *
 * The available variables are:
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#appconfigdir | $APPCONFIG},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#appdatadir | $APPDATA},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#applocaldatadir | $APPLOCALDATA},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#appcachedir | $APPCACHE},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#applogdir | $APPLOG},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#audiodir | $AUDIO},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#cachedir | $CACHE},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#configdir | $CONFIG},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#datadir | $DATA},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#localdatadir | $LOCALDATA},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#desktopdir | $DESKTOP},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#documentdir | $DOCUMENT},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#downloaddir | $DOWNLOAD},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#executabledir | $EXE},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#fontdir | $FONT},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#homedir | $HOME},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#picturedir | $PICTURE},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#publicdir | $PUBLIC},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#runtimedir | $RUNTIME},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#templatedir | $TEMPLATE},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#videodir | $VIDEO},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#resourcedir | $RESOURCE},
 * {@linkcode https://v2.tauri.app/reference/javascript/api/namespacepath/#tempdir | $TEMP}.
 *
 * Trying to execute any API with a URL not configured on the scope results in a promise rejection due to denied access.
 *
 * @module
 */

import { BaseDirectory } from '@tauri-apps/api/path'
import { Channel, invoke, Resource } from '@tauri-apps/api/core'

/**
 * Defines how the offset given to {@linkcode FileHandle.seek} is interpreted.
 */
enum SeekMode {
  /** The offset is relative to the start of the file. */
  Start = 0,
  /** The offset is relative to the current cursor position. */
  Current = 1,
  /** The offset is relative to the end of the file. */
  End = 2
}

/**
 * A FileInfo describes a file and is returned by `stat`, `lstat` or `fstat`.
 *
 * @since 2.0.0
 */
interface FileInfo {
  /**
   * True if this is info for a regular file. Mutually exclusive to
   * `FileInfo.isDirectory` and `FileInfo.isSymlink`.
   */
  isFile: boolean
  /**
   * True if this is info for a regular directory. Mutually exclusive to
   * `FileInfo.isFile` and `FileInfo.isSymlink`.
   */
  isDirectory: boolean
  /**
   * True if this is info for a symlink. Mutually exclusive to
   * `FileInfo.isFile` and `FileInfo.isDirectory`.
   */
  isSymlink: boolean
  /**
   * The size of the file, in bytes.
   */
  size: number
  /**
   * The last modification time of the file. This corresponds to the `mtime`
   * field from `stat` on Linux/Mac OS and `ftLastWriteTime` on Windows. This
   * may not be available on all platforms.
   */
  mtime: Date | null
  /**
   * The last access time of the file. This corresponds to the `atime`
   * field from `stat` on Unix and `ftLastAccessTime` on Windows. This may not
   * be available on all platforms.
   */
  atime: Date | null
  /**
   * The creation time of the file. This corresponds to the `birthtime`
   * field from `stat` on Mac/BSD and `ftCreationTime` on Windows. This may
   * not be available on all platforms.
   */
  birthtime: Date | null
  /** Whether this is a readonly (unwritable) file. */
  readonly: boolean
  /**
   * This field contains the file system attribute information for a file
   * or directory. For possible values and their descriptions, see
   * {@link https://docs.microsoft.com/en-us/windows/win32/fileio/file-attribute-constants | File Attribute Constants} in the Windows Dev Center
   *
   * #### Platform-specific
   *
   * - **macOS / Linux / Android / iOS:** Unsupported.
   */
  fileAttributes: number | null
  /**
   * ID of the device containing the file.
   *
   * #### Platform-specific
   *
   * - **Windows:** Unsupported.
   */
  dev: number | null
  /**
   * Inode number.
   *
   * #### Platform-specific
   *
   * - **Windows:** Unsupported.
   */
  ino: number | null
  /**
   * The underlying raw `st_mode` bits that contain the standard Unix
   * permissions for this file/directory.
   *
   * #### Platform-specific
   *
   * - **Windows:** Unsupported.
   */
  mode: number | null
  /**
   * Number of hard links pointing to this file.
   *
   * #### Platform-specific
   *
   * - **Windows:** Unsupported.
   */
  nlink: number | null
  /**
   * User ID of the owner of this file.
   *
   * #### Platform-specific
   *
   * - **Windows:** Unsupported.
   */
  uid: number | null
  /**
   * Group ID of the owner of this file.
   *
   * #### Platform-specific
   *
   * - **Windows:** Unsupported.
   */
  gid: number | null
  /**
   * Device ID of this file.
   *
   * #### Platform-specific
   *
   * - **Windows:** Unsupported.
   */
  rdev: number | null
  /**
   * Blocksize for filesystem I/O.
   *
   * #### Platform-specific
   *
   * - **Windows:** Unsupported.
   */
  blksize: number | null
  /**
   * Number of blocks allocated to the file, in 512-byte units.
   *
   * #### Platform-specific
   *
   * - **Windows:** Unsupported.
   */
  blocks: number | null
}

interface UnparsedFileInfo {
  isFile: boolean
  isDirectory: boolean
  isSymlink: boolean
  size: number
  mtime: number | null
  atime: number | null
  birthtime: number | null
  readonly: boolean
  fileAttributes: number
  dev: number | null
  ino: number | null
  mode: number | null
  nlink: number | null
  uid: number | null
  gid: number | null
  rdev: number | null
  blksize: number | null
  blocks: number | null
}
function parseFileInfo(r: UnparsedFileInfo): FileInfo {
  return {
    isFile: r.isFile,
    isDirectory: r.isDirectory,
    isSymlink: r.isSymlink,
    size: r.size,
    mtime: r.mtime !== null ? new Date(r.mtime) : null,
    atime: r.atime !== null ? new Date(r.atime) : null,
    birthtime: r.birthtime !== null ? new Date(r.birthtime) : null,
    readonly: r.readonly,
    fileAttributes: r.fileAttributes,
    dev: r.dev,
    ino: r.ino,
    mode: r.mode,
    nlink: r.nlink,
    uid: r.uid,
    gid: r.gid,
    rdev: r.rdev,
    blksize: r.blksize,
    blocks: r.blocks
  }
}

// https://mstn.github.io/2018/06/08/fixed-size-arrays-in-typescript/
type FixedSizeArray<T, N extends number> = ReadonlyArray<T> & {
  length: N
}

// https://gist.github.com/zapthedingbat/38ebfbedd98396624e5b5f2ff462611d
/** Converts a big-endian eight byte array to number  */
function fromBytes(buffer: FixedSizeArray<number, 8>): number {
  const bytes = new Uint8ClampedArray(buffer)
  const size = bytes.byteLength
  let x = 0
  for (let i = 0; i < size; i++) {
    // eslint-disable-next-line security/detect-object-injection
    const byte = bytes[i]
    x *= 0x100
    x += byte
  }
  return x
}

/**
 *  The Tauri abstraction for reading and writing files.
 *
 * @since 2.0.0
 */
class FileHandle extends Resource {
  /**
   * Reads up to `p.byteLength` bytes into `p`. It resolves to the number of
   * bytes read (`0` < `n` <= `p.byteLength`) and rejects if any error
   * encountered. Even if `read()` resolves to `n` < `p.byteLength`, it may
   * use all of `p` as scratch space during the call. If some data is
   * available but not `p.byteLength` bytes, `read()` conventionally resolves
   * to what is available instead of waiting for more.
   *
   * When `read()` encounters end-of-file condition, it resolves to EOF
   * (`null`).
   *
   * When `read()` encounters an error, it rejects with an error.
   *
   * Callers should always process the `n` > `0` bytes returned before
   * considering the EOF (`null`). Doing so correctly handles I/O errors that
   * happen after reading some bytes and also both of the allowed EOF
   * behaviors.
   *
   * @example
   * ```typescript
   * import { open, BaseDirectory } from "@tauri-apps/plugin-fs"
   * // if "$APPCONFIG/foo/bar.txt" contains the text "hello world":
   * const file = await open("foo/bar.txt", { baseDir: BaseDirectory.AppConfig });
   * const buf = new Uint8Array(100);
   * const numberOfBytesRead = await file.read(buf); // 11 bytes
   * const text = new TextDecoder().decode(buf);  // "hello world"
   * await file.close();
   * ```
   *
   * @param buffer The buffer the file contents are read into.
   * @returns A promise resolving to the number of bytes read, or `null` when the end of the file was reached.
   * @since 2.0.0
   */
  async read(buffer: Uint8Array): Promise<number | null> {
    if (buffer.byteLength === 0) {
      return 0
    }

    const data = await invoke<ArrayBuffer | number[]>('plugin:fs|read', {
      rid: this.rid,
      len: buffer.byteLength
    })

    // Rust side will never return an empty array for this command and
    // ensure there is at least 8 elements there.
    //
    // This is an optimization to include the number of read bytes (as bigendian bytes)
    // at the end of returned array to avoid serialization overhead of separate values.
    const nread = fromBytes(data.slice(-8) as FixedSizeArray<number, 8>)

    const bytes = data instanceof ArrayBuffer ? new Uint8Array(data) : data
    buffer.set(bytes.slice(0, bytes.length - 8))

    return nread === 0 ? null : nread
  }

  /**
   * Seek sets the offset for the next `read()` or `write()` to offset,
   * interpreted according to `whence`: `Start` means relative to the
   * start of the file, `Current` means relative to the current offset,
   * and `End` means relative to the end. Seek resolves to the new offset
   * relative to the start of the file.
   *
   * Seeking to an offset before the start of the file is an error. Seeking to
   * any positive offset is legal, but the behavior of subsequent I/O
   * operations on the underlying object is implementation-dependent.
   * It returns the number of cursor position.
   *
   * @example
   * ```typescript
   * import { open, SeekMode, BaseDirectory } from '@tauri-apps/plugin-fs';
   *
   * // Given hello.txt pointing to file with "Hello world", which is 11 bytes long:
   * const file = await open('hello.txt', { read: true, write: true, truncate: true, create: true, baseDir: BaseDirectory.AppLocalData });
   * await file.write(new TextEncoder().encode("Hello world"));
   *
   * // Seek 6 bytes from the start of the file
   * console.log(await file.seek(6, SeekMode.Start)); // "6"
   * // Seek 2 more bytes from the current position
   * console.log(await file.seek(2, SeekMode.Current)); // "8"
   * // Seek backwards 2 bytes from the end of the file
   * console.log(await file.seek(-2, SeekMode.End)); // "9" (e.g. 11-2)
   *
   * await file.close();
   * ```
   *
   * @param offset The number of bytes the cursor is moved by.
   * @param whence Defines the position the `offset` is relative to.
   * @returns A promise resolving to the new cursor position, relative to the start of the file.
   * @since 2.0.0
   */
  async seek(offset: number, whence: SeekMode): Promise<number> {
    return await invoke('plugin:fs|seek', {
      rid: this.rid,
      offset,
      whence
    })
  }

  /**
   * Returns a {@linkcode FileInfo } for this file.
   *
   * @example
   * ```typescript
   * import { open, BaseDirectory } from '@tauri-apps/plugin-fs';
   * const file = await open("file.txt", { read: true, baseDir: BaseDirectory.AppLocalData });
   * const fileInfo = await file.stat();
   * console.log(fileInfo.isFile); // true
   * await file.close();
   * ```
   *
   * @returns A promise resolving to the metadata of this file.
   * @since 2.0.0
   */
  async stat(): Promise<FileInfo> {
    const res = await invoke<UnparsedFileInfo>('plugin:fs|fstat', {
      rid: this.rid
    })

    return parseFileInfo(res)
  }

  /**
   * Truncates or extends this file, to reach the specified `len`.
   * If `len` is not specified then the entire file contents are truncated.
   *
   * @example
   * ```typescript
   * import { open, BaseDirectory } from '@tauri-apps/plugin-fs';
   *
   * // truncate the entire file
   * const file = await open("my_file.txt", { read: true, write: true, create: true, baseDir: BaseDirectory.AppLocalData });
   * await file.truncate();
   *
   * // truncate part of the file
   * const file = await open("my_file.txt", { read: true, write: true, create: true, baseDir: BaseDirectory.AppLocalData });
   * await file.write(new TextEncoder().encode("Hello World"));
   * await file.truncate(7);
   * const data = new Uint8Array(32);
   * await file.read(data);
   * console.log(new TextDecoder().decode(data)); // Hello W
   * await file.close();
   * ```
   *
   * @param len The length the file is truncated or extended to, in bytes. When not provided the entire file contents are truncated.
   * @since 2.0.0
   */
  async truncate(len?: number): Promise<void> {
    await invoke('plugin:fs|ftruncate', {
      rid: this.rid,
      len
    })
  }

  /**
   * Writes `data.byteLength` bytes from `data` to the underlying data stream. It
   * resolves to the number of bytes written from `data` (`0` <= `n` <=
   * `data.byteLength`) or reject with the error encountered that caused the
   * write to stop early. `write()` must reject with a non-null error if
   * would resolve to `n` < `data.byteLength`. `write()` must not modify the
   * slice data, even temporarily.
   *
   * @example
   * ```typescript
   * import { open, BaseDirectory } from '@tauri-apps/plugin-fs';
   * const encoder = new TextEncoder();
   * const data = encoder.encode("Hello world");
   * const file = await open("bar.txt", { write: true, baseDir: BaseDirectory.AppLocalData });
   * const bytesWritten = await file.write(data); // 11
   * await file.close();
   * ```
   *
   * @param data The bytes written to the file.
   * @returns A promise resolving to the number of bytes written.
   * @since 2.0.0
   */
  async write(data: Uint8Array): Promise<number> {
    return await invoke('plugin:fs|write', {
      rid: this.rid,
      data
    })
  }
}

/**
 * Options for the `create` function, which creates or truncates a file.
 *
 * @since 2.0.0
 */
interface CreateOptions {
  /** Base directory for `path` */
  baseDir?: BaseDirectory
}

/**
 * Creates a file if none exists or truncates an existing file and resolves to
 *  an instance of {@linkcode FileHandle }.
 *
 * @example
 * ```typescript
 * import { create, BaseDirectory } from "@tauri-apps/plugin-fs"
 * const file = await create("foo/bar.txt", { baseDir: BaseDirectory.AppConfig });
 * await file.write(new TextEncoder().encode("Hello world"));
 * await file.close();
 * ```
 *
 * @param path The path of the file, relative to `options.baseDir` when it is provided.
 * @param options Options defining the base directory of `path`.
 * @returns A promise resolving to the handle of the created file.
 * @since 2.0.0
 */
async function create(
  path: string | URL,
  options?: CreateOptions
): Promise<FileHandle> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  const rid = await invoke<number>('plugin:fs|create', {
    path: path instanceof URL ? path.toString() : path,
    options
  })

  return new FileHandle(rid)
}

/**
 * Options for the `open` function, defining how the file is opened and which operations are allowed on it.
 *
 * @since 2.0.0
 */
interface OpenOptions {
  /**
   * Sets the option for read access. This option, when `true`, means that the
   * file should be read-able if opened.
   */
  read?: boolean
  /**
   * Sets the option for write access. This option, when `true`, means that
   * the file should be write-able if opened. If the file already exists,
   * any write calls on it will overwrite its contents, by default without
   * truncating it.
   */
  write?: boolean
  /**
   * Sets the option for the append mode. This option, when `true`, means that
   * writes will append to a file instead of overwriting previous contents.
   * Note that setting `{ write: true, append: true }` has the same effect as
   * setting only `{ append: true }`.
   */
  append?: boolean
  /**
   * Sets the option for truncating a previous file. If a file is
   * successfully opened with this option set it will truncate the file to `0`
   * size if it already exists. The file must be opened with write access
   * for truncate to work.
   */
  truncate?: boolean
  /**
   * Sets the option to allow creating a new file, if one doesn't already
   * exist at the specified path. Requires write or append access to be
   * used.
   */
  create?: boolean
  /**
   * Defaults to `false`. If set to `true`, no file, directory, or symlink is
   * allowed to exist at the target location. Requires write or append
   * access to be used. When createNew is set to `true`, create and truncate
   * are ignored.
   */
  createNew?: boolean
  /**
   * Permissions to use if creating the file (defaults to `0o666`, before
   * the process's umask).
   * Ignored on Windows.
   */
  mode?: number
  /** Base directory for `path` */
  baseDir?: BaseDirectory
}

/**
 * Open a file and resolve to an instance of {@linkcode FileHandle}. The
 * file does not need to previously exist if using the `create` or `createNew`
 * open options. It is the callers responsibility to close the file when finished
 * with it.
 *
 * @example
 * ```typescript
 * import { open, BaseDirectory } from "@tauri-apps/plugin-fs"
 * const file = await open("foo/bar.txt", { read: true, write: true, baseDir: BaseDirectory.AppLocalData });
 * // Do work with file
 * await file.close();
 * ```
 *
 * @param path The path of the file, relative to `options.baseDir` when it is provided.
 * @param options Options defining the base directory of `path` and how the file is opened.
 * @returns A promise resolving to the handle of the open file.
 * @since 2.0.0
 */
async function open(
  path: string | URL,
  options?: OpenOptions
): Promise<FileHandle> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  const rid = await invoke<number>('plugin:fs|open', {
    path: path instanceof URL ? path.toString() : path,
    options
  })

  return new FileHandle(rid)
}

/**
 * Options for the `copyFile` function, defining the base directory of each path.
 *
 * @since 2.0.0
 */
interface CopyFileOptions {
  /** Base directory for `fromPath`. */
  fromPathBaseDir?: BaseDirectory
  /** Base directory for `toPath`. */
  toPathBaseDir?: BaseDirectory
}

/**
 * Copies the contents and permissions of one file to another specified path, by default creating a new file if needed, else overwriting.
 * @example
 * ```typescript
 * import { copyFile, BaseDirectory } from '@tauri-apps/plugin-fs';
 * await copyFile('app.conf', 'app.conf.bk', { fromPathBaseDir: BaseDirectory.AppConfig, toPathBaseDir: BaseDirectory.AppConfig });
 * ```
 *
 * @param fromPath The path of the file to copy from.
 * @param toPath The path of the file to copy to.
 * @param options Options defining the base directory of each path.
 * @since 2.0.0
 */
async function copyFile(
  fromPath: string | URL,
  toPath: string | URL,
  options?: CopyFileOptions
): Promise<void> {
  if (
    (fromPath instanceof URL && fromPath.protocol !== 'file:')
    || (toPath instanceof URL && toPath.protocol !== 'file:')
  ) {
    throw new TypeError('Must be a file URL.')
  }

  await invoke('plugin:fs|copy_file', {
    fromPath: fromPath instanceof URL ? fromPath.toString() : fromPath,
    toPath: toPath instanceof URL ? toPath.toString() : toPath,
    options
  })
}

/**
 * Options for the `mkdir` function, which creates a directory.
 *
 * @since 2.0.0
 */
interface MkdirOptions {
  /** Permissions to use when creating the directory (defaults to `0o777`, before the process's umask). Ignored on Windows. */
  mode?: number
  /**
   * Defaults to `false`. If set to `true`, means that any intermediate directories will also be created (as with the shell command `mkdir -p`).
   * */
  recursive?: boolean
  /** Base directory for `path` */
  baseDir?: BaseDirectory
}

/**
 * Creates a new directory with the specified path.
 * @example
 * ```typescript
 * import { mkdir, BaseDirectory } from '@tauri-apps/plugin-fs';
 * await mkdir('users', { baseDir: BaseDirectory.AppLocalData });
 * ```
 *
 * @param path The path of the directory to create.
 * @param options Options defining the base directory of `path`, the directory permissions and whether intermediate directories are created.
 * @since 2.0.0
 */
async function mkdir(
  path: string | URL,
  options?: MkdirOptions
): Promise<void> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  await invoke('plugin:fs|mkdir', {
    path: path instanceof URL ? path.toString() : path,
    options
  })
}

/**
 * Options for the `readDir` function, which lists the entries of a directory.
 *
 * @since 2.0.0
 */
interface ReadDirOptions {
  /** Base directory for `path` */
  baseDir?: BaseDirectory
}

/**
 * A disk entry which is either a file, a directory or a symlink.
 *
 * This is the result of the {@linkcode readDir}.
 *
 * @since 2.0.0
 */
interface DirEntry {
  /** The name of the entry (file name with extension or directory name). */
  name: string
  /** Specifies whether this entry is a directory or not. */
  isDirectory: boolean
  /** Specifies whether this entry is a file or not. */
  isFile: boolean
  /** Specifies whether this entry is a symlink or not. */
  isSymlink: boolean
}

/**
 * Reads the directory given by path and returns an array of `DirEntry`.
 * @example
 * ```typescript
 * import { readDir, BaseDirectory } from '@tauri-apps/plugin-fs';
 * import { join } from '@tauri-apps/api/path';
 * const dir = 'users';
 * const entries = await readDir(dir, { baseDir: BaseDirectory.AppLocalData });
 * await processEntriesRecursively(dir, entries);
 * async function processEntriesRecursively(parent, entries) {
 *   for (const entry of entries) {
 *     console.log(`Entry: ${entry.name}`);
 *     if (entry.isDirectory) {
 *       const entryPath = await join(parent, entry.name);
 *       await processEntriesRecursively(entryPath, await readDir(entryPath, { baseDir: BaseDirectory.AppLocalData }));
 *     }
 *   }
 * }
 * ```
 *
 * @param path The path of the directory to read.
 * @param options Options defining the base directory of `path`.
 * @returns A promise resolving to the list of entries in the directory.
 * @since 2.0.0
 */
async function readDir(
  path: string | URL,
  options?: ReadDirOptions
): Promise<DirEntry[]> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  return await invoke('plugin:fs|read_dir', {
    path: path instanceof URL ? path.toString() : path,
    options
  })
}

/**
 * Options for the functions that read a file, such as `readFile` and `readTextFile`.
 *
 * @since 2.0.0
 */
interface ReadFileOptions {
  /** Base directory for `path` */
  baseDir?: BaseDirectory
  /** Text encoding to use when reading a text file. Defaults to 'utf-8'. */
  encoding?: string
}

/**
 * Reads and resolves to the entire contents of a file as an array of bytes.
 * TextDecoder can be used to transform the bytes to string if required.
 * @example
 * ```typescript
 * import { readFile, BaseDirectory } from '@tauri-apps/plugin-fs';
 * const contents = await readFile('avatar.png', { baseDir: BaseDirectory.Resource });
 * ```
 *
 * @param path The path of the file to read.
 * @param options Options defining the base directory of `path`.
 * @returns A promise resolving to the contents of the file as bytes.
 * @since 2.0.0
 */
async function readFile(
  path: string | URL,
  options?: ReadFileOptions
): Promise<Uint8Array<ArrayBuffer>> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  const arr = await invoke<ArrayBuffer | number[]>('plugin:fs|read_file', {
    path: path instanceof URL ? path.toString() : path,
    options
  })

  return arr instanceof ArrayBuffer ? new Uint8Array(arr) : Uint8Array.from(arr)
}

/**
 * Reads and returns the entire contents of a file as a string using the specified encoding (default: UTF-8).
 * @example
 * ```typescript
 * import { readTextFile, BaseDirectory } from '@tauri-apps/plugin-fs';
 * const contents = await readTextFile('app.conf', { baseDir: BaseDirectory.AppConfig });
 * ```
 *
 * @param path The path of the file to read.
 * @param options Options defining the base directory of `path` and the text encoding.
 * @returns A promise resolving to the contents of the file as a string.
 * @since 2.0.0
 */
async function readTextFile(
  path: string | URL,
  options?: ReadFileOptions
): Promise<string> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  const arr = await invoke<ArrayBuffer | number[]>('plugin:fs|read_text_file', {
    path: path instanceof URL ? path.toString() : path,
    options
  })

  const bytes = arr instanceof ArrayBuffer ? arr : Uint8Array.from(arr)

  return new TextDecoder(options?.encoding ?? 'utf-8').decode(bytes)
}

/**
 * Returns an async {@linkcode AsyncIterableIterator} over the lines of a file, decoded using the specified encoding (default: UTF-8).
 * @example
 * ```typescript
 * import { readTextFileLines, BaseDirectory } from '@tauri-apps/plugin-fs';
 * const lines = await readTextFileLines('app.conf', { baseDir: BaseDirectory.AppConfig });
 * for await (const line of lines) {
 *   console.log(line);
 * }
 * ```
 * You could also call {@linkcode AsyncIterableIterator.next} to advance the
 * iterator so you can lazily read the next line whenever you want.
 *
 * @param path The path of the file to read.
 * @param options Options defining the base directory of `path` and the text encoding.
 * @returns A promise resolving to an iterator over the lines of the file.
 * @since 2.0.0
 */
async function readTextFileLines(
  path: string | URL,
  options?: ReadFileOptions
): Promise<AsyncIterableIterator<string>> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  const pathStr = path instanceof URL ? path.toString() : path

  return await Promise.resolve({
    path: pathStr,
    rid: null as number | null,

    async next(): Promise<IteratorResult<string>> {
      const decoder = new TextDecoder(options?.encoding ?? 'utf-8')

      if (this.rid === null) {
        // Use the normalized encoding label for options.
        const encoding = decoder.encoding

        this.rid = await invoke<number>('plugin:fs|read_text_file_lines', {
          path: pathStr,
          options: options != null ? { ...options, encoding } : undefined
        })
      }

      let arr: ArrayBuffer | number[]
      try {
        arr = await invoke<ArrayBuffer | number[]>(
          'plugin:fs|read_text_file_lines_next',
          { rid: this.rid }
        )
      } catch (error) {
        // the resource is closed on errors, the next iteration starts over
        this.rid = null
        throw error
      }

      const bytes =
        arr instanceof ArrayBuffer ? new Uint8Array(arr) : Uint8Array.from(arr)

      // Rust side will never return an empty array for this command and
      // ensure there is at least one elements there.
      //
      // This is an optimization to include whether we finished iteration or not (1 or 0)
      // at the end of returned array to avoid serialization overhead of separate values.
      const done = bytes[bytes.byteLength - 1] === 1

      if (done) {
        // a full iteration is over, reset rid for next iteration
        this.rid = null
        return { value: null, done }
      }

      const line = decoder.decode(bytes.slice(0, bytes.byteLength - 1))

      return {
        value: line,
        done
      }
    },

    // called when a `for await` loop exits early (`break`, `return` or `throw`)
    async return(): Promise<IteratorResult<string>> {
      if (this.rid !== null) {
        const rid = this.rid
        this.rid = null
        // close the file, otherwise it stays open until the webview is destroyed
        await new Resource(rid).close()
      }
      return { value: null, done: true }
    },

    [Symbol.asyncIterator](): AsyncIterableIterator<string> {
      return this
    }
  })
}

/**
 * Options for the `remove` function, which deletes a file or a directory.
 *
 * @since 2.0.0
 */
interface RemoveOptions {
  /** Defaults to `false`. If set to `true`, path will be removed even if it's a non-empty directory. */
  recursive?: boolean
  /** Base directory for `path` */
  baseDir?: BaseDirectory
}

/**
 * Removes the named file or directory.
 * If the directory is not empty and the `recursive` option isn't set to true, the promise will be rejected.
 * @example
 * ```typescript
 * import { remove, BaseDirectory } from '@tauri-apps/plugin-fs';
 * await remove('users/file.txt', { baseDir: BaseDirectory.AppLocalData });
 * await remove('users', { baseDir: BaseDirectory.AppLocalData });
 * ```
 *
 * @param path The path of the file or directory to remove.
 * @param options Options defining the base directory of `path` and whether directories are removed recursively.
 * @since 2.0.0
 */
async function remove(
  path: string | URL,
  options?: RemoveOptions
): Promise<void> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  await invoke('plugin:fs|remove', {
    path: path instanceof URL ? path.toString() : path,
    options
  })
}

/**
 * Options for the `rename` function, defining the base directory of each path.
 *
 * @since 2.0.0
 */
interface RenameOptions {
  /** Base directory for `oldPath`. */
  oldPathBaseDir?: BaseDirectory
  /** Base directory for `newPath`. */
  newPathBaseDir?: BaseDirectory
}

/**
 * Renames (moves) oldpath to newpath. Paths may be files or directories.
 * If newpath already exists and is not a directory, rename() replaces it.
 * OS-specific restrictions may apply when oldpath and newpath are in different directories.
 *
 * On Unix, this operation does not follow symlinks at either path.
 *
 * @example
 * ```typescript
 * import { rename, BaseDirectory } from '@tauri-apps/plugin-fs';
 * await rename('avatar.png', 'deleted.png', { oldPathBaseDir: BaseDirectory.AppData, newPathBaseDir: BaseDirectory.AppLocalData });
 * ```
 *
 * @param oldPath The path of the file or directory to rename.
 * @param newPath The path the file or directory is renamed to.
 * @param options Options defining the base directory of each path.
 * @since 2.0.0
 */
async function rename(
  oldPath: string | URL,
  newPath: string | URL,
  options?: RenameOptions
): Promise<void> {
  if (
    (oldPath instanceof URL && oldPath.protocol !== 'file:')
    || (newPath instanceof URL && newPath.protocol !== 'file:')
  ) {
    throw new TypeError('Must be a file URL.')
  }

  await invoke('plugin:fs|rename', {
    oldPath: oldPath instanceof URL ? oldPath.toString() : oldPath,
    newPath: newPath instanceof URL ? newPath.toString() : newPath,
    options
  })
}

/**
 * Options for the `stat` and `lstat` functions, which read the metadata of a path.
 *
 * @since 2.0.0
 */
interface StatOptions {
  /** Base directory for `path`. */
  baseDir?: BaseDirectory
}

/**
 * Resolves to a {@linkcode FileInfo} for the specified `path`. Will always
 * follow symlinks but will reject if the symlink points to a path outside of the scope.
 *
 * @example
 * ```typescript
 * import { stat, BaseDirectory } from '@tauri-apps/plugin-fs';
 * const fileInfo = await stat("hello.txt", { baseDir: BaseDirectory.AppLocalData });
 * console.log(fileInfo.isFile); // true
 * ```
 *
 * @param path The path of the file or directory to inspect.
 * @param options Options defining the base directory of `path`.
 * @returns A promise resolving to the metadata of the file or directory.
 * @since 2.0.0
 */
async function stat(
  path: string | URL,
  options?: StatOptions
): Promise<FileInfo> {
  const res = await invoke<UnparsedFileInfo>('plugin:fs|stat', {
    path: path instanceof URL ? path.toString() : path,
    options
  })

  return parseFileInfo(res)
}

/**
 * Resolves to a {@linkcode FileInfo} for the specified `path`. If `path` is a
 * symlink, information for the symlink will be returned instead of what it
 * points to.
 *
 * @example
 * ```typescript
 * import { lstat, BaseDirectory } from '@tauri-apps/plugin-fs';
 * const fileInfo = await lstat("hello.txt", { baseDir: BaseDirectory.AppLocalData });
 * console.log(fileInfo.isFile); // true
 * ```
 *
 * @param path The path of the file, directory or symlink to inspect.
 * @param options Options defining the base directory of `path`.
 * @returns A promise resolving to the metadata of the path itself.
 * @since 2.0.0
 */
async function lstat(
  path: string | URL,
  options?: StatOptions
): Promise<FileInfo> {
  const res = await invoke<UnparsedFileInfo>('plugin:fs|lstat', {
    path: path instanceof URL ? path.toString() : path,
    options
  })

  return parseFileInfo(res)
}

/**
 * Options for the `truncate` function, which truncates or extends a file.
 *
 * @since 2.0.0
 */
interface TruncateOptions {
  /** Base directory for `path`. */
  baseDir?: BaseDirectory
}

/**
 * Truncates or extends the specified file, to reach the specified `len`.
 * If `len` is `0` or not specified, then the entire file contents are truncated.
 *
 * @example
 * ```typescript
 * import { truncate, readTextFile, writeTextFile, BaseDirectory } from '@tauri-apps/plugin-fs';
 * // truncate the entire file
 * await truncate("my_file.txt", 0, { baseDir: BaseDirectory.AppLocalData });
 *
 * // truncate part of the file
 * const filePath = "file.txt";
 * await writeTextFile(filePath, "Hello World", { baseDir: BaseDirectory.AppLocalData });
 * await truncate(filePath, 7, { baseDir: BaseDirectory.AppLocalData });
 * const data = await readTextFile(filePath, { baseDir: BaseDirectory.AppLocalData });
 * console.log(data);  // "Hello W"
 * ```
 *
 * @param path The path of the file to truncate or extend.
 * @param len The length the file is resized to, in bytes. Defaults to `0`.
 * @param options Options defining the base directory of `path`.
 * @since 2.0.0
 */
async function truncate(
  path: string | URL,
  len?: number,
  options?: TruncateOptions
): Promise<void> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  await invoke('plugin:fs|truncate', {
    path: path instanceof URL ? path.toString() : path,
    len,
    options
  })
}

/**
 * Options for the `writeFile` and `writeTextFile` functions, defining how the file is opened before writing to it.
 *
 * @since 2.0.0
 */
interface WriteFileOptions {
  /** Defaults to `false`. If set to `true`, will append to a file instead of overwriting previous contents. */
  append?: boolean
  /** Sets the option to allow creating a new file, if one doesn't already exist at the specified path (defaults to `true`). */
  create?: boolean
  /** Sets the option to create a new file, failing if it already exists. */
  createNew?: boolean
  /** File permissions. Ignored on Windows. */
  mode?: number
  /** Base directory for `path` */
  baseDir?: BaseDirectory
}

/**
 * Write `data` to the given `path`, by default creating a new file if needed, else overwriting.
 * @example
 * ```typescript
 * import { writeFile, BaseDirectory } from '@tauri-apps/plugin-fs';
 *
 * let encoder = new TextEncoder();
 * let data = encoder.encode("Hello World");
 * await writeFile('file.txt', data, { baseDir: BaseDirectory.AppLocalData });
 * ```
 *
 * @param path The path of the file to write to.
 * @param data The bytes written to the file, either as a buffer or as a stream of chunks.
 * @param options Options defining the base directory of `path` and how the file is opened.
 * @since 2.0.0
 */
async function writeFile(
  path: string | URL,
  data: Uint8Array | ReadableStream<Uint8Array>,
  options?: WriteFileOptions
): Promise<void> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  if (data instanceof ReadableStream) {
    const file = await open(path, {
      read: false,
      create: true,
      write: true,
      ...options,
      // overwrite the previous contents, like when writing a buffer
      truncate: !options?.append
    })
    const reader = data.getReader()

    try {
      while (true) {
        const { done, value } = await reader.read()
        if (done) break
        await file.write(value)
      }
    } finally {
      reader.releaseLock()
      await file.close()
    }
  } else {
    await invoke('plugin:fs|write_file', data, {
      headers: {
        path: encodeURIComponent(path instanceof URL ? path.toString() : path),
        options: JSON.stringify(options)
      }
    })
  }
}

/**
 * Writes UTF-8 string `data` to the given `path`, by default creating a new file if needed, else overwriting.
 *
 * @example
 * ```typescript
 * import { writeTextFile, BaseDirectory } from '@tauri-apps/plugin-fs';
 *
 * await writeTextFile('file.txt', "Hello world", { baseDir: BaseDirectory.AppLocalData });
 * ```
 *
 * @param path The path of the file to write to.
 * @param data The UTF-8 string written to the file.
 * @param options Options defining the base directory of `path` and how the file is opened.
 * @since 2.0.0
 */
async function writeTextFile(
  path: string | URL,
  data: string,
  options?: WriteFileOptions
): Promise<void> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  const encoder = new TextEncoder()

  await invoke('plugin:fs|write_text_file', encoder.encode(data), {
    headers: {
      path: encodeURIComponent(path instanceof URL ? path.toString() : path),
      options: JSON.stringify(options)
    }
  })
}

/**
 * Options for the `exists` function, which checks whether a path exists.
 *
 * @since 2.0.0
 */
interface ExistsOptions {
  /** Base directory for `path`. */
  baseDir?: BaseDirectory
}

/**
 * Check if a path exists.
 * @example
 * ```typescript
 * import { exists, BaseDirectory } from '@tauri-apps/plugin-fs';
 * // Check if the `$APPDATA/avatar.png` file exists
 * await exists('avatar.png', { baseDir: BaseDirectory.AppData });
 * ```
 *
 * @param path The path to check.
 * @param options Options defining the base directory of `path`.
 * @returns A promise resolving to `true` when the path exists, `false` otherwise.
 * @since 2.0.0
 */
async function exists(
  path: string | URL,
  options?: ExistsOptions
): Promise<boolean> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  return await invoke('plugin:fs|exists', {
    path: path instanceof URL ? path.toString() : path,
    options
  })
}

/**
 * Options for the `watchImmediate` function, which reports file system changes as they happen.
 *
 * @since 2.0.0
 */
interface WatchOptions {
  /** Watch a directory recursively */
  recursive?: boolean
  /** Base directory for `path` */
  baseDir?: BaseDirectory
}

/**
 * Options for the `watch` function, which reports file system changes after a debounce delay.
 *
 * @since 2.0.0
 */
interface DebouncedWatchOptions extends WatchOptions {
  /**
   * The debounce delay in milliseconds. Changes that happen within this
   * window are grouped and reported together. Defaults to `2000`.
   */
  delayMs?: number
}

/**
 * A file system change reported to the callback of `watch` or `watchImmediate`.
 *
 * @since 2.0.0
 */
interface WatchEvent {
  /** The kind of change that was detected. */
  type: WatchEventKind
  /** The paths affected by the change. */
  paths: string[]
  /** Additional attributes reported by the underlying file system watcher. */
  attrs: unknown
}

/**
 * The kind of file system change described by a `WatchEvent`.
 *
 * @since 2.0.0
 */
type WatchEventKind =
  | 'any'
  | { access: WatchEventKindAccess }
  | { create: WatchEventKindCreate }
  | { modify: WatchEventKindModify }
  | { remove: WatchEventKindRemove }
  | 'other'

/**
 * Describes how a file or directory was accessed.
 *
 * @since 2.0.0
 */
type WatchEventKindAccess =
  | { kind: 'any' }
  | { kind: 'close'; mode: 'any' | 'execute' | 'read' | 'write' | 'other' }
  | { kind: 'open'; mode: 'any' | 'execute' | 'read' | 'write' | 'other' }
  | { kind: 'other' }

/**
 * Describes which kind of entry was created.
 *
 * @since 2.0.0
 */
type WatchEventKindCreate =
  | { kind: 'any' }
  | { kind: 'file' }
  | { kind: 'folder' }
  | { kind: 'other' }

/**
 * Describes what was modified on a file or directory.
 *
 * @since 2.0.0
 */
type WatchEventKindModify =
  | { kind: 'any' }
  | { kind: 'data'; mode: 'any' | 'size' | 'content' | 'other' }
  | {
      kind: 'metadata'
      mode:
        | 'any'
        | 'access-time'
        | 'write-time'
        | 'permissions'
        | 'ownership'
        | 'extended'
        | 'other'
    }
  | { kind: 'rename'; mode: 'any' | 'to' | 'from' | 'both' | 'other' }
  | { kind: 'other' }

/**
 * Describes which kind of entry was removed.
 *
 * @since 2.0.0
 */
type WatchEventKindRemove =
  | { kind: 'any' }
  | { kind: 'file' }
  | { kind: 'folder' }
  | { kind: 'other' }

// TODO: Remove this in v3, return `Watcher` instead
/**
 * Stops watching the paths it was created for. Returned by `watch` and `watchImmediate`.
 *
 * @since 2.0.0
 */
type UnwatchFn = () => void

class Watcher extends Resource {}

async function watchInternal(
  paths: string | string[] | URL | URL[],
  cb: (event: WatchEvent) => void,
  options: DebouncedWatchOptions
): Promise<UnwatchFn> {
  const watchPaths = Array.isArray(paths) ? paths : [paths]

  for (const path of watchPaths) {
    if (path instanceof URL && path.protocol !== 'file:') {
      throw new TypeError('Must be a file URL.')
    }
  }

  const onEvent = new Channel<WatchEvent>()
  onEvent.onmessage = cb

  const rid: number = await invoke('plugin:fs|watch', {
    paths: watchPaths.map((p) => (p instanceof URL ? p.toString() : p)),
    options,
    onEvent
  })

  const watcher = new Watcher(rid)

  return () => {
    void watcher.close()
  }
}

// TODO: Return `Watcher` instead in v3
/**
 * Watch changes (after a delay) on files or directories.
 *
 * Events that happen within the `delayMs` window are grouped and delivered in a single callback call.
 * Requires the `watch` Cargo feature of the Rust plugin to be enabled.
 *
 * On Windows and macOS, `watch` first records an ID for every file and directory under the
 * watched paths (the whole tree with `recursive: true`), which it uses to match renames.
 * On Windows this opens each entry, and on macOS it reads each entry's metadata, so starting
 * `watch` on a large folder or a network drive can take a long time.
 * `watchImmediate` doesn't do this.
 *
 * @example
 * ```typescript
 * import { watch, BaseDirectory } from '@tauri-apps/plugin-fs';
 *
 * const unwatch = await watch(
 *   'app.conf',
 *   (event) => console.log(event.type, event.paths),
 *   { baseDir: BaseDirectory.AppConfig, delayMs: 500 }
 * );
 *
 * // stop watching when you are done
 * unwatch();
 * ```
 *
 * @param paths The path or list of paths to watch. Each path can be a string or a `file://` URL.
 * @param cb The callback executed for each batch of file system changes.
 * @param options Options defining the base directory of the paths, the debounce delay and whether directories are watched recursively.
 * @returns A promise resolving to a function that stops watching the given paths.
 * @since 2.0.0
 */
async function watch(
  paths: string | string[] | URL | URL[],
  cb: (event: WatchEvent) => void,
  options?: DebouncedWatchOptions
): Promise<UnwatchFn> {
  return await watchInternal(paths, cb, {
    delayMs: 2000,
    ...options
  })
}

// TODO: Return `Watcher` instead in v3
/**
 * Watch changes on files or directories.
 *
 * Unlike `watch`, changes are reported as soon as they are detected, without a debounce delay.
 * Requires the `watch` Cargo feature of the Rust plugin to be enabled.
 *
 * @example
 * ```typescript
 * import { watchImmediate, BaseDirectory } from '@tauri-apps/plugin-fs';
 *
 * const unwatch = await watchImmediate(
 *   'logs',
 *   (event) => console.log(event.type, event.paths),
 *   { baseDir: BaseDirectory.AppLog, recursive: true }
 * );
 *
 * // stop watching when you are done
 * unwatch();
 * ```
 *
 * @param paths The path or list of paths to watch. Each path can be a string or a `file://` URL.
 * @param cb The callback executed for each file system change.
 * @param options Options defining the base directory of the paths and whether directories are watched recursively.
 * @returns A promise resolving to a function that stops watching the given paths.
 * @since 2.0.0
 */
async function watchImmediate(
  paths: string | string[] | URL | URL[],
  cb: (event: WatchEvent) => void,
  options?: WatchOptions
): Promise<UnwatchFn> {
  return await watchInternal(paths, cb, {
    ...options,
    delayMs: undefined
  })
}

/**
 * Options for the `size` function.
 *
 * @since 2.6.0
 */
interface SizeOptions {
  /** Base directory for `path`. */
  baseDir?: BaseDirectory
}

/**
 * Get the size of a file or directory. For files, the `stat` functions can be used as well.
 *
 * If `path` is a directory, this function will recursively iterate over every file and every directory inside of `path` and therefore will be very time consuming if used on larger directories.
 *
 * @example
 * ```typescript
 * import { size, BaseDirectory } from '@tauri-apps/plugin-fs';
 * // Get the size of the `$APPDATA/tauri` directory.
 * const dirSize = await size('tauri', { baseDir: BaseDirectory.AppData });
 * console.log(dirSize); // 1024
 * ```
 *
 * @param path The path of the file or directory to measure.
 * @param options Options defining the base directory of `path` (since 2.6.0).
 * @returns A promise resolving to the size in bytes.
 * @since 2.1.0
 */
async function size(
  path: string | URL,
  options?: SizeOptions
): Promise<number> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  return await invoke('plugin:fs|size', {
    path: path instanceof URL ? path.toString() : path,
    options
  })
}

/**
 * Starts accessing a security-scoped resource for the given file URL.
 * This should be called when you're accessing a file that was opened
 * using a security-scoped URL (e.g., from a file picker).
 *
 * Note that accessing security-scoped resources is automatically managed by the plugin on iOS, so you don't need to call this function
 * unless you want to manage the scope manually.
 *
 * You must call {@linkcode stopAccessingSecurityScopedResource} when you're done accessing the resource.
 *
 * #### Platform-specific
 *
 * - **iOS:** Starts accessing the security-scoped resource.
 * - **Other platforms:** does nothing.
 *
 * @example
 * ```typescript
 * import { startAccessingSecurityScopedResource } from '@tauri-apps/plugin-fs';
 *
 * const filePath = 'file:///path/to/file.txt';
 * await startAccessingSecurityScopedResource(filePath);
 * // ... use the resource ...
 * ```
 *
 * @param path The path or `file://` URL of the resource to start accessing.
 * @since 2.5.0
 */
async function startAccessingSecurityScopedResource(
  path: string | URL
): Promise<void> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  await invoke('plugin:fs|start_accessing_security_scoped_resource', {
    path: path instanceof URL ? path.toString() : path
  })
}

/**
 * Stops accessing a security-scoped resource for the given file URL.
 * This should be called when you're done accessing a file that was opened
 * using a security-scoped URL (e.g., from a file picker) when using manual tracking via {@linkcode startAccessingSecurityScopedResource}.
 *
 * #### Platform-specific
 *
 * - **iOS:** Stops accessing the security-scoped resource.
 * - **Other platforms:** does nothing.
 *
 * @example
 * ```typescript
 * import { stopAccessingSecurityScopedResource } from '@tauri-apps/plugin-fs';
 *
 * const filePath = 'file:///path/to/file.txt';
 * await startAccessingSecurityScopedResource(filePath);
 * // ... use the resource ...
 * // when you're done with the resource:
 * await stopAccessingSecurityScopedResource(filePath);
 * ```
 *
 * @param path The path or `file://` URL of the resource to stop accessing.
 * @since 2.5.0
 */
async function stopAccessingSecurityScopedResource(
  path: string | URL
): Promise<void> {
  if (path instanceof URL && path.protocol !== 'file:') {
    throw new TypeError('Must be a file URL.')
  }

  await invoke('plugin:fs|stop_accessing_security_scoped_resource', {
    path: path instanceof URL ? path.toString() : path
  })
}

/**
 * Permissions retained with an Android persistable URI bookmark.
 *
 * @since 2.10.0
 */
interface PersistableBookmarkOptions {
  /** Whether to retain read permission. Defaults to `true`. */
  read?: boolean
  /** Whether to retain write permission. Defaults to `false`. */
  write?: boolean
}

/**
 * The path resolved from bookmark data and whether the bookmark needs refreshing.
 *
 * @since 2.10.0
 */
interface ReturnedBookmark {
  path: string
  shouldRefresh: boolean
}

/**
 * Creates a bookmark for a file URL or path that can be stored and resolved later.
 *
 * #### Platform-specific
 *
 * - **iOS:** Creates a security-scoped bookmark.
 * - **Android:** Persists the requested permissions for a `content://` URI.
 * - **Other platforms:** Encodes the path as bookmark data.
 *
 * @example
 * ```typescript
 * import { takePersistableBookmark } from '@tauri-apps/plugin-fs'
 *
 * const bookmark = await takePersistableBookmark('file:///path/to/file.txt')
 * ```
 *
 * @param path The path or URL to create a bookmark for.
 * @param options Permissions to retain on Android.
 * @since 2.10.0
 */
async function takePersistableBookmark(
  path: string | URL,
  options?: PersistableBookmarkOptions
): Promise<number[]> {
  if (
    path instanceof URL
    && path.protocol !== 'file:'
    && path.protocol !== 'content:'
  ) {
    throw new TypeError('Must be a file or content URL.')
  }

  return await invoke('plugin:fs|take_persistable_bookmark', {
    path: path instanceof URL ? path.toString() : path,
    options
  })
}

/**
 * Releases retained permissions for a previously bookmarked path.
 *
 * #### Platform-specific
 *
 * - **iOS and other platforms:** Does nothing.
 * - **Android:** Releases the requested permissions for a `content://` URI.
 *
 * @example
 * ```typescript
 * import { releasePersistableBookmark } from '@tauri-apps/plugin-fs'
 *
 * await releasePersistableBookmark('content://provider/document/1')
 * ```
 *
 * @param path The path or URL whose permissions should be released.
 * @param options Permissions to release on Android.
 * @since 2.10.0
 */
async function releasePersistableBookmark(
  path: string | URL,
  options?: PersistableBookmarkOptions
): Promise<void> {
  if (
    path instanceof URL
    && path.protocol !== 'file:'
    && path.protocol !== 'content:'
  ) {
    throw new TypeError('Must be a file or content URL.')
  }

  await invoke('plugin:fs|release_persistable_bookmark', {
    path: path instanceof URL ? path.toString() : path,
    options
  })
}

/**
 * Resolves bookmark data to its original path or URL.
 *
 * @example
 * ```typescript
 * import { getPathFromBookmark, takePersistableBookmark } from '@tauri-apps/plugin-fs'
 *
 * const bookmark = await takePersistableBookmark('file:///path/to/file.txt')
 * const resolved = await getPathFromBookmark(bookmark)
 * ```
 *
 * @param bookmark The data returned by {@linkcode takePersistableBookmark}.
 * @since 2.10.0
 */
async function getPathFromBookmark(
  bookmark: number[]
): Promise<ReturnedBookmark> {
  return await invoke('plugin:fs|get_path_from_bookmark', { bookmark })
}

export type {
  CreateOptions,
  OpenOptions,
  CopyFileOptions,
  MkdirOptions,
  DirEntry,
  ReadDirOptions,
  ReadFileOptions,
  RemoveOptions,
  RenameOptions,
  StatOptions,
  TruncateOptions,
  WriteFileOptions,
  ExistsOptions,
  SizeOptions,
  FileInfo,
  WatchOptions,
  DebouncedWatchOptions,
  WatchEvent,
  WatchEventKind,
  WatchEventKindAccess,
  WatchEventKindCreate,
  WatchEventKindModify,
  WatchEventKindRemove,
  UnwatchFn,
  PersistableBookmarkOptions,
  ReturnedBookmark
}

export {
  BaseDirectory,
  FileHandle,
  create,
  open,
  copyFile,
  mkdir,
  readDir,
  readFile,
  readTextFile,
  readTextFileLines,
  remove,
  rename,
  SeekMode,
  stat,
  lstat,
  truncate,
  writeFile,
  writeTextFile,
  exists,
  watch,
  watchImmediate,
  size,
  startAccessingSecurityScopedResource,
  stopAccessingSecurityScopedResource,
  takePersistableBookmark,
  releasePersistableBookmark,
  getPathFromBookmark
}
