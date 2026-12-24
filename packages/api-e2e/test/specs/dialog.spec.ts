// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

import { browser, expect } from '@wdio/globals'
import {
  describePlugin,
  eventually,
  itOn,
  platform,
  tauri,
  tauriError
} from '../helpers/index.js'

type DialogOutcome = { value: string } | { error: string }
type DialogPage = Window & { __e2eDialog?: DialogOutcome }

function dialogOutcome(): Promise<DialogOutcome | null> {
  return tauri(() => (window as DialogPage).__e2eDialog ?? null)
}

// A previous spec can leave multiple native alerts over the app.
async function dismissIosAlerts(webview: string): Promise<void> {
  await browser.switchAppiumContext('NATIVE_APP')
  try {
    await browser.waitUntil(
      async () => {
        try {
          await browser.dismissAlert()
          return false
        } catch (error) {
          if (error instanceof Error && error.name === 'no such alert')
            return true
          throw error
        }
      },
      { timeout: 10_000, timeoutMsg: 'could not clear pending iOS alerts' }
    )
  } finally {
    await browser.switchAppiumContext(webview)
  }
}

describePlugin('dialog', { mobileOnly: true }, () => {
  itOn('ios', 'rejects save when the file name is too long', async () => {
    // iOS creates a file with this name before presenting the picker.
    const error = await tauriError((api) =>
      api.dialog.save({ defaultPath: 'x'.repeat(300) + '.pdf' })
    )
    expect(error).toContain('NSCocoaErrorDomain Code=514')
  })

  it('resolves message with Ok after native confirmation', async () => {
    const title = 'Tauri e2e message dialog'
    const webview = (await browser.getAppiumContext()) as string
    if (platform === 'ios') {
      await dismissIosAlerts(webview)
    }

    // Let the script return while the alert is still waiting for a native tap.
    await tauri((api, title) => {
      const page = window as DialogPage
      page.__e2eDialog = undefined
      api.dialog
        .message('Confirm this message', { title, buttons: 'OkCancel' })
        .then(
          (value) => {
            page.__e2eDialog = { value }
          },
          (error: unknown) => {
            page.__e2eDialog = {
              error: error instanceof Error ? error.message : String(error)
            }
          }
        )
    }, title)

    await browser.switchAppiumContext('NATIVE_APP')
    try {
      const android = platform === 'android'
      const alertTitle = browser.$(
        android
          ? `android=new UiSelector().text("${title}")`
          : `-ios predicate string:type == "XCUIElementTypeStaticText" AND label == "${title}"`
      )
      const ok = browser.$(
        android
          ? 'android=new UiSelector().clickable(true).textMatches("(?i)^ok$")'
          : '-ios predicate string:type == "XCUIElementTypeButton" AND label == "Ok"'
      )
      await alertTitle.waitForDisplayed({ timeout: 30_000 })
      await ok.waitForDisplayed({ timeout: 15_000 })

      // Read the promise state while the alert is open, before confirming it.
      await browser.switchAppiumContext(webview)
      expect(await dialogOutcome()).toBeNull()
      await browser.switchAppiumContext('NATIVE_APP')

      await alertTitle.waitForDisplayed({ timeout: 15_000 })
      await ok.waitForDisplayed({ timeout: 15_000 })
      // A tap can be ignored while the alert animates in.
      let clicked = false
      await browser.waitUntil(
        async () => {
          if (!(await alertTitle.isExisting())) {
            if (!clicked) {
              throw new Error('the message dialog closed before tapping Ok')
            }
            return true
          }
          await ok.click()
          clicked = true
          return false
        },
        { timeout: 15_000, timeoutMsg: 'the message dialog did not close' }
      )
    } finally {
      await browser.switchAppiumContext(webview)
    }

    const outcome = await eventually(
      async () => {
        const result = await dialogOutcome()
        if (result === null) {
          throw new Error('message did not settle after native confirmation')
        }
        return result
      },
      { timeout: 15_000 }
    )
    expect(outcome).toEqual({ value: 'Ok' })
  })
})
