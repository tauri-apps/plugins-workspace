// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

/**
 * In-app updates for Tauri applications: check the configured endpoints for a new release,
 * download it and install it.
 *
 * @module
 */

import { invoke, Channel, Resource } from '@tauri-apps/api/core'

/**
 * How a {@link check} uses the in-memory HTTP cache, see {@link CheckOptions.cacheMode}.
 *
 * @since 2.15.0
 */
type CacheMode = 'default' | 'bypass' | 'checkNow'

/** Options used when checking for updates */
interface CheckOptions {
  /**
   * The headers to send along with the update check request.
   */
  headers?: HeadersInit
  /**
   * Timeout in milliseconds
   */
  timeout?: number
  /**
   * A proxy url to be used when checking and downloading updates.
   * Ignored when {@linkcode noProxy} is `true`.
   */
  proxy?: string
  /**
   * Disable all proxies, including system proxies and {@linkcode proxy}, when checking and downloading updates.
   *
   * @since 2.15.0
   */
  noProxy?: boolean
  /**
   * Target identifier for the running application. This is sent to the backend.
   */
  target?: string
  /**
   * Overrides the default caching behavior for this check.
   * The most commonly used ones:
   * - `default` when just displaying whether there's a new update and for low-priority background checks.
   * - `checkNow` when the user explicitly wants to refresh with a "check for updates now" button.
   *
   * Has no effect unless the plugin is built with its `cache` cargo feature.
   *
   * @since 2.15.0
   */
  cacheMode?: CacheMode
}

/** Options used when downloading an update */
interface DownloadOptions {
  /**
   * The headers to send along with the update download request.
   */
  headers?: HeadersInit
  /**
   * Timeout in milliseconds
   */
  timeout?: number
}

/** Options used when installing an update */
interface InstallOptions {
  /**
   * If the Windows installer should restart the app after installed, default is `true`
   */
  restartAfterInstall?: boolean
}

interface UpdateMetadata {
  rid: number
  currentVersion: string
  version: string
  date?: string
  body?: string
  rawJson: Record<string, unknown>
}

/** Updater download event */
type DownloadEvent =
  | { event: 'Started'; data: { contentLength?: number } }
  | { event: 'Progress'; data: { chunkLength: number } }
  | { event: 'Finished' }

/**
 * An update announced by the update server, as returned by {@linkcode check}.
 *
 * It holds a resource on the Rust side, so call {@linkcode Update.close} when you are done with it
 * without installing it.
 *
 * @since 2.0.0
 */
class Update extends Resource {
  // TODO: remove this field in v3
  /**
   * Whether an update is available.
   *
   * @deprecated This is always true, check if the return value is `null` instead when using {@linkcode check}
   */
  available: boolean
  /**
   * The version of the application that is currently running.
   */
  currentVersion: string
  /**
   * The version announced by the update server.
   */
  version: string
  /**
   * The publish date of the update as an RFC 3339 string, when the server provided one.
   */
  date?: string
  /**
   * The release notes of the update, when the server provided them.
   */
  body?: string
  /**
   * The raw update manifest returned by the server, useful when it contains
   * additional fields that the updater itself does not handle.
   */
  rawJson: Record<string, unknown>
  private downloadedBytes?: Resource

  /**
   * Creates an update from the metadata returned by the backend.
   * You should not need to call this yourself, use {@linkcode check} instead.
   *
   * @param metadata The update information returned by the backend, including the resource identifier of the update.
   *
   * @example
   * ```typescript
   * import { check } from '@tauri-apps/plugin-updater';
   * // the update instance is created for you by `check`
   * const update = await check();
   * ```
   */
  constructor(metadata: UpdateMetadata) {
    super(metadata.rid)
    this.available = true
    this.currentVersion = metadata.currentVersion
    this.version = metadata.version
    this.date = metadata.date
    this.body = metadata.body
    this.rawJson = metadata.rawJson
  }

  /**
   * Downloads the updater package. Call {@linkcode install} later to install it.
   *
   * @example
   * ```typescript
   * import { check } from '@tauri-apps/plugin-updater';
   *
   * const update = await check();
   * if (update) {
   *   let downloaded = 0;
   *   await update.download((event) => {
   *     if (event.event === 'Progress') {
   *       downloaded += event.data.chunkLength;
   *       console.log(`downloaded ${downloaded} bytes`);
   *     }
   *   });
   *   await update.install();
   * }
   * ```
   *
   * @param onEvent Callback invoked with a `Started` event when the first chunk is received, a `Progress` event for every downloaded chunk and a `Finished` event when the download completes.
   * @param options The headers and the timeout to use for the download request.
   */
  async download(
    onEvent?: (progress: DownloadEvent) => void,
    options?: DownloadOptions
  ): Promise<void> {
    const channel = new Channel<DownloadEvent>()
    if (onEvent) {
      channel.onmessage = onEvent
    }
    const downloadedBytesRid = await invoke<number>('plugin:updater|download', {
      onEvent: channel,
      rid: this.rid,
      ...options,
      headers: toRustHeaders(options?.headers)
    })
    // release the bytes of a previous download, which would otherwise be kept
    // in memory until the webview is destroyed
    await this.downloadedBytes?.close().catch(() => {})
    this.downloadedBytes = new Resource(downloadedBytesRid)
  }

  /**
   * Install downloaded updater package. Must be called after {@linkcode download}.
   *
   * ## Platform-specific:
   *
   * - **Windows:** This function exits the app after launching the updater installer successfully
   * - **macOS / Linux:** You need to relaunch the app to run the newly install version
   * - **Android / iOS / BSD:** Unsupported, rejects with an unsupported OS error. Updates can still be checked and downloaded there with a custom `target`, but not installed.
   *
   * @example
   * ```typescript
   * import { check } from '@tauri-apps/plugin-updater';
   *
   * const update = await check();
   * if (update) {
   *   await update.download();
   *   await update.install();
   * }
   * ```
   *
   * @param options Options for the installation, such as whether the Windows installer should restart the app afterwards.
   */
  async install(options?: InstallOptions): Promise<void> {
    if (!this.downloadedBytes) {
      throw new Error('Update.install called before Update.download')
    }

    await invoke('plugin:updater|install', {
      updateRid: this.rid,
      bytesRid: this.downloadedBytes.rid,
      ...options
    })

    // Don't need to call close, we did it in rust side already
    this.downloadedBytes = undefined
  }

  /**
   * Downloads the updater package and installs it
   *
   * ## Platform-specific:
   *
   * - **Windows:** This function exits the app after launching the updater installer successfully
   * - **macOS / Linux:** You need to relaunch the app to run the newly install version
   * - **Android / iOS / BSD:** Unsupported, rejects with an unsupported OS error. Updates can still be checked and downloaded there with a custom `target`, but not installed.
   *
   * @example
   * ```typescript
   * import { check } from '@tauri-apps/plugin-updater';
   *
   * const update = await check();
   * if (update) {
   *   await update.downloadAndInstall((event) => {
   *     console.log(event.event);
   *   });
   * }
   * ```
   *
   * @param onEvent Callback invoked with a `Started` event when the first chunk is received, a `Progress` event for every downloaded chunk and a `Finished` event when the download completes.
   * @param options The headers and the timeout to use for the download request, and the installation options.
   */
  async downloadAndInstall(
    onEvent?: (progress: DownloadEvent) => void,
    options?: DownloadOptions & InstallOptions
  ): Promise<void> {
    const channel = new Channel<DownloadEvent>()
    if (onEvent) {
      channel.onmessage = onEvent
    }
    await invoke('plugin:updater|download_and_install', {
      onEvent: channel,
      rid: this.rid,
      ...options,
      headers: toRustHeaders(options?.headers)
    })
  }

  /**
   * Releases the update resource and the downloaded bytes held by the backend.
   *
   * @example
   * ```typescript
   * import { check } from '@tauri-apps/plugin-updater';
   *
   * const update = await check();
   * if (update) {
   *   await update.close();
   * }
   * ```
   */
  async close(): Promise<void> {
    await this.downloadedBytes?.close()
    await super.close()
  }
}

/**
 * Checks the configured endpoints for an available update.
 *
 * @example
 * ```typescript
 * import { check } from '@tauri-apps/plugin-updater';
 *
 * const update = await check();
 * if (update) {
 *   console.log(`update ${update.version} is available`);
 *   await update.downloadAndInstall();
 * }
 * ```
 *
 * @param options The headers, timeout, proxy, noProxy and target to use for the update check request.
 *
 * @returns A promise resolving to the available {@linkcode Update}, or `null` when no update is available.
 *
 * @since 2.0.0
 */
async function check(options?: CheckOptions): Promise<Update | null> {
  const metadata = await invoke<UpdateMetadata | null>('plugin:updater|check', {
    ...options,
    headers: toRustHeaders(options?.headers)
  })
  return metadata ? new Update(metadata) : null
}

/**
 * Converts headers to an {@linkcode Array<[string, string]>}, which is what the Rust side expects,
 * without modifying the caller's options.
 */
function toRustHeaders(
  headers?: HeadersInit
): Array<[string, string]> | undefined {
  return headers ? Array.from(new Headers(headers).entries()) : undefined
}

export type { CacheMode, CheckOptions, DownloadOptions, DownloadEvent }
export { check, Update }
