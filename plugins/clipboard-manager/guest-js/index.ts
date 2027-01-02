// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

/**
 * Read and write to the system clipboard.
 *
 * @module
 */

import { invoke } from '@tauri-apps/api/core'
import { Image, transformImage } from '@tauri-apps/api/image'

/**
 * Writes plain text to the clipboard.
 * @example
 * ```typescript
 * import { writeText, readText } from '@tauri-apps/plugin-clipboard-manager';
 * await writeText('Tauri is awesome!');
 * assert(await readText(), 'Tauri is awesome!');
 * ```
 *
 * @param text The plain text to write to the clipboard.
 * @param opts Additional configuration for the write operation.
 * @param opts.label A label describing the copied content. **Android only**, ignored on other platforms.
 * @returns A promise indicating the success or failure of the operation.
 *
 * @since 2.0.0
 */
async function writeText(
  text: string,
  opts?: { label?: string }
): Promise<void> {
  await invoke('plugin:clipboard-manager|write_text', {
    label: opts?.label,
    text
  })
}

/**
 * Gets the clipboard content as plain text.
 * @example
 * ```typescript
 * import { readText } from '@tauri-apps/plugin-clipboard-manager';
 * const clipboardText = await readText();
 * ```
 * @returns A promise resolving to the clipboard contents as plain text.
 * @since 2.0.0
 */
async function readText(): Promise<string> {
  return await invoke('plugin:clipboard-manager|read_text')
}

/**
 * Writes image buffer to the clipboard.
 *
 * #### Platform-specific
 *
 * - **Android / iOS:** Not supported.
 *
 * @example
 * ```typescript
 * import { writeImage } from '@tauri-apps/plugin-clipboard-manager';
 * const buffer = [
 *   // A red pixel
 *   255, 0, 0, 255,
 *
 *  // A green pixel
 *   0, 255, 0, 255,
 * ];
 * await writeImage(buffer);
 * ```
 *
 * @param image The image to write, as a path, raw RGBA bytes, or an existing {@link Image}.
 * @returns A promise indicating the success or failure of the operation.
 *
 * @since 2.0.0
 */
async function writeImage(
  image: string | Image | Uint8Array | ArrayBuffer | number[]
): Promise<void> {
  await invoke('plugin:clipboard-manager|write_image', {
    image: transformImage(image)
  })
}

/**
 * Gets the clipboard content as Uint8Array image.
 *
 * This reads image data, such as an image copied from a browser. If the user copied an image file
 * in a file manager, use {@linkcode readFiles} to get its path instead.
 *
 * #### Platform-specific
 *
 * - **Android / iOS:** Not supported.
 *
 * @example
 * ```typescript
 * import { readImage } from '@tauri-apps/plugin-clipboard-manager';
 *
 * const clipboardImage = await readImage();
 * const blob = new Blob([await clipboardImage.rgba()], { type: 'image' })
 * const url = URL.createObjectURL(blob)
 * ```
 * @returns A promise resolving to the clipboard contents as an {@link Image}.
 * @since 2.0.0
 */
async function readImage(): Promise<Image> {
  return await invoke<number>('plugin:clipboard-manager|read_image').then(
    (rid) => new Image(rid)
  )
}

/**
 * Gets the paths of the files copied to the clipboard, for example from a file manager.
 *
 * The promise is rejected if the clipboard does not contain files.
 *
 * This only returns the paths. To read the files with the `fs` plugin,
 * they must be allowed by its scope.
 *
 * #### Platform-specific
 *
 * - **Android / iOS:** Not supported.
 *
 * @example
 * ```typescript
 * import { readFiles } from '@tauri-apps/plugin-clipboard-manager';
 * const paths = await readFiles();
 * ```
 * @returns A promise resolving to the absolute paths of the copied files and directories.
 * @since 2.6.0
 */
async function readFiles(): Promise<string[]> {
  return await invoke('plugin:clipboard-manager|read_files')
}

/**
 * * Writes HTML or fallbacks to write provided plain text to the clipboard.
 *
 * #### Platform-specific
 *
 * - **Android / iOS:** Not supported.
 *
 * @example
 * ```typescript
 * import { writeHtml } from '@tauri-apps/plugin-clipboard-manager';
 * await writeHtml('<h1>Tauri is awesome!</h1>', 'plaintext');
 * // The following will write "<h1>Tauri is awesome</h1>" as plain text
 * await writeHtml('<h1>Tauri is awesome!</h1>', '<h1>Tauri is awesome</h1>');
 * // we can read html data only as a string so there's just readText(), no readHtml()
 * assert(await readText(), '<h1>Tauri is awesome!</h1>');
 * ```
 *
 * @param html The HTML markup to write to the clipboard.
 * @param altText The plain text fallback written alongside the HTML, used by targets that cannot render it.
 * @returns A promise indicating the success or failure of the operation.
 *
 * @since 2.0.0
 */
async function writeHtml(html: string, altText?: string): Promise<void> {
  await invoke('plugin:clipboard-manager|write_html', {
    html,
    altText
  })
}

/**
 * Clears the clipboard.
 *
 * #### Platform-specific
 *
 * - **Android:** Only supported on SDK 28+. For older releases we write an empty string to the clipboard instead.
 *
 * @example
 * ```typescript
 * import { clear } from '@tauri-apps/plugin-clipboard-manager';
 * await clear();
 * ```
 * @since 2.0.0
 */
async function clear(): Promise<void> {
  await invoke('plugin:clipboard-manager|clear')
}

/**
 * Writes sensitive plain text, such as a password, to the clipboard.
 *
 * The text is marked so the system doesn't keep or share it: on Windows it is excluded from
 * clipboard history and cloud sync, on macOS and Linux clipboard managers are asked to skip it,
 * on Android it is flagged as sensitive so the clipboard preview hides it,
 * and on iOS it is not synced to other devices.
 *
 * @example
 * ```typescript
 * import { writeSecret } from '@tauri-apps/plugin-clipboard-manager';
 * await writeSecret('my-password');
 * ```
 *
 * @param text The plain text to write to the clipboard.
 * @returns A promise indicating the success or failure of the operation.
 *
 * @since 2.5.0
 */
async function writeSecret(text: string): Promise<void> {
  await invoke('plugin:clipboard-manager|write_secret', { text })
}

export {
  writeText,
  readText,
  writeHtml,
  clear,
  readImage,
  writeImage,
  readFiles,
  writeSecret
}
