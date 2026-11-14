// Dialogs, failures and limits inside a tab (plan VS2-06, VS5-01 `06-dialogs`): password, size limits, damaged and unsupported files, links, copy.
import { byId, check, click, clearClipboard, clipboardText, closeAllEditors, expectKind, extensionState, onlyFrame, openFile, openReady, page, quickOpen, shot, suite, test, until } from "../lib/harness.mjs";

await suite("password and failures", {}, async () => {
  await test("[F-VSC-14] a password-protected Word file asks for the password, says when it is wrong, and opens with the right one", async () => {
    // Scenario: secret.docx; the dialog is the design system's, inside the tab
    // The dialog shows before the document has a name on screen, so the only editor is the one to look at
    await closeAllEditors();
    await openFile("secret.docx");
    const frame = await onlyFrame();
    await byId(frame, "password-modal").waitFor({ timeout: 20000 });
    await byId(frame, "password-input").fill("not-the-password");
    await click(byId(frame, "password-open"));
    await byId(frame, "password-wrong").waitFor({ timeout: 15000 });
    await byId(frame, "password-input").fill("DocViewer1");
    await click(byId(frame, "password-open"));
    await byId(frame, "paged-viewport").waitFor({ timeout: 20000 });
    await expectKind("secret.docx", "word");
    // The password and the file name never reach the log
    const log = (await extensionState()).log.join("\n");
    check(!log.includes("DocViewer1") && !log.includes("secret"), "the output channel holds the password or the file name");
    await closeAllEditors();
  });

  await test("[F-VSC-14] cancelling the password dialog leaves the tab usable, and a PDF asks the same question", async () => {
    // Scenario: cancel; then a protected PDF
    await closeAllEditors();
    await openFile("secret.pdf");
    const frame = await onlyFrame();
    await byId(frame, "password-modal").waitFor({ timeout: 20000 });
    await click(byId(frame, "password-cancel"));
    await until(async () => (await byId(frame, "password-modal").count()) === 0, "the dialog to close");
    // Nothing went wrong, so the tab says so quietly: no skeleton for ever, and a way to the text editor
    await byId(frame, "embedded-empty").waitFor({ timeout: 10000 });
    await closeAllEditors();
  });

  await test("[F-VSC-14] a damaged file shows the error state with Reopen with Text Editor, which swaps the tab for the text editor", async () => {
    // Scenario: corrupt.docx is not a zip; the engine refuses it with a typed error
    await closeAllEditors();
    await openFile("corrupt.docx");
    const frame = await onlyFrame();
    await byId(frame, "error-state").waitFor({ timeout: 20000 });
    // The error state explains the problem and offers Reopen with Text Editor, but no file picker (a tab has no home screen)
    check(((await byId(frame, "error-detail").textContent()) ?? "").length > 0, "the error says nothing");
    check((await byId(frame, "error-choose").count()) === 0, "the error offers a picker the tab does not have");
    await shot("failure-corrupt");
    await click(byId(frame, "error-reopen-as-text"));
    await until(async () => (await page().locator(".editor-instance .monaco-editor").count()) > 0, "the text editor");
    await closeAllEditors();
  });

  await test("[F-VSC-14] an old binary deck (.ppt) is not claimed by ViewDocs, and 'Open With' shows core's clear refusal", async () => {
    // Scenario: .ppt is not registered, so Quick Open uses VS Code; forcing ViewDocs onto it shows the message
    await quickOpen("old.ppt");
    await page().waitForTimeout(1200);
    check(!(await extensionState()).sessions.some((s) => s.name === "old.ppt"), "ViewDocs opened a .ppt by default");
    await closeAllEditors();
    // Forcing ViewDocs onto it (Open With) shows core's refusal in the tab
    await openFile("old.ppt");
    const frame = await onlyFrame();
    await byId(frame, "error-state").waitFor({ timeout: 20000 });
    await closeAllEditors();
  });

  await test("[F-VSC-14] a PDF with no objects fails with the error state, not a blank tab", async () => {
    // Scenario: broken.pdf starts like a PDF and holds nothing
    await openFile("broken.pdf");
    const frame = await onlyFrame();
    await byId(frame, "error-state").waitFor({ timeout: 20000 });
    await closeAllEditors();
  });
});

await suite("size limits", { env: { DOCVIEWER_E2E_LIMITS: JSON.stringify({ softFileBytes: 1000, maxFileBytes: 6000 }) } }, async () => {
  await test("[F-VSC-14] a file above the soft limit asks first: Cancel stops, Open anyway opens it", async () => {
    // Scenario: sample.docx is 4.5 KB; the soft limit is 1 KB
    await openFile("sample.docx");
    let frame = await onlyFrame();
    await byId(frame, "large-file-modal").waitFor({ timeout: 20000 });
    check(((await byId(frame, "large-file-name").textContent()) ?? "").includes("sample.docx"), "the dialog does not name the file");
    // Cancel stops the open and leaves the quiet "not opened" card; the file is never read
    await click(byId(frame, "large-cancel"));
    await until(async () => (await byId(frame, "large-file-modal").count()) === 0, "the dialog to close");
    check((await byId(frame, "paged-viewport").count()) === 0, "a cancelled file opened anyway");
    await byId(frame, "embedded-empty").waitFor({ timeout: 10000 });
    await closeAllEditors();
    await openFile("sample.docx");
    frame = await onlyFrame();
    await byId(frame, "large-file-modal").waitFor({ timeout: 20000 });
    // "Open anyway" reads the file after all and shows the document
    await click(byId(frame, "large-open"));
    await byId(frame, "paged-viewport").waitFor({ timeout: 20000 });
    await closeAllEditors();
  });

  await test("[F-VSC-14] a file above the hard limit is refused before any byte is read, with the limit in the message", async () => {
    // Scenario: secret.docx is 7 KB; the hard limit is 6 KB
    await openFile("secret.docx");
    const frame = await onlyFrame();
    await byId(frame, "error-state").waitFor({ timeout: 20000 });
    check(/limit|large|too big/i.test((await byId(frame, "error-detail").textContent()) ?? ""), "the message does not say the file is too large");
    await closeAllEditors();
  });
});

await suite("links and copy", {}, async () => {
  await test("[F-VSC-18] a web link asks once in the viewer and then reaches the host; a javascript: link never does", async () => {
    // Scenario: links.docx has four links: web, mail, script, local file (the plan's open question Q7: the double prompt)
    const frame = await openReady("links.docx");
    await byId(frame, "page-link").first().waitFor({ timeout: 20000 });
    const links = byId(frame, "page-link");
    check((await links.count()) >= 3, "the document's links are not clickable");
    // 1. The web link: core's confirmation in the viewer first
    await click(links.nth(0));
    await byId(frame, "link-modal").waitFor({ timeout: 10000 });
    await click(byId(frame, "link-open"));

    // 2. The host was asked to open exactly that URL (a test run records it; VS Code's own openExternal asks nothing more, see the ADR)
    await until(async () => (await extensionState()).openedUrls.includes("https://example.com/guide"), "the host to receive the confirmed link");
    // 3. The script link is blocked by core: no confirmation, and VS Code is not asked anything
    await click(links.nth(2));
    await page().waitForTimeout(800);
    check((await byId(frame, "link-modal").count()) === 0, "a javascript: link showed the open confirmation");
    check((await extensionState()).openedUrls.every((u) => u.startsWith("https:")), "a blocked link reached the host");
    await closeAllEditors();
  });

  await test("[F-VSC-18] copying selected text puts it on VS Code's clipboard", async () => {
    // Scenario: select the first line of the document and copy it
    const frame = await openReady("links.docx");
    await byId(frame, "text-layer").first().waitFor({ timeout: 20000 });
    await clearClipboard();
    const run = byId(frame, "text-layer").first().locator("span").first();
    const box = await run.boundingBox();
    check(box, "no text run to select");
    // A triple click selects a paragraph
    await page().mouse.move(box.x + 6, box.y + box.height / 2);
    await page().waitForTimeout(150);
    await page().mouse.click(box.x + 6, box.y + box.height / 2, { clickCount: 3 });
    await page().keyboard.press("ControlOrMeta+c");
    await until(async () => (await clipboardText()).length > 0, "text on the clipboard");
    check((await clipboardText()).includes("Links"), `the clipboard holds "${(await clipboardText()).slice(0, 40)}"`);
    await closeAllEditors();
  });
});
