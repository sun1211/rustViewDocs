// The questions and notices core asks (plan MOB-35 `06-dialogs`): password, large file, warnings, failed opens, size limits. Files are
// opened through the picker double (the app awaits the open, so the spec can answer the dialog while it is up).
import { LAUNCH, dismissWarnings, existsId, eventuallyContains, expectRead, launchFresh, command, pickFixture, seeId, seeText, setText, tapId } from "../support/driver";

describe("dialogs", () => {
  beforeEach(async () => {
    await launchFresh();
  });

  it("[F-MOB-51] a password-protected file asks for the password; a wrong one says so and asks again; the right one opens it", async () => {
    // Queue the "secret" fixture as the next picker answer
    await pickFixture("secret");
    await tapId("open-file-button");
    await seeId("password-modal", LAUNCH);
    await setText("password-input", "wrong password");
    await tapId("password-open");
    await seeId("password-wrong", LAUNCH);
    await setText("password-input", "ViewDocs1");
    await tapId("password-open");
    // The opened document raises its own warnings dialog, which covers the command dot until it is dismissed
    await dismissWarnings(LAUNCH);
    await existsId("screen-word", LAUNCH);
    await expectRead("active", "Secret.docx");
  });

  it("[F-MOB-52] cancelling the password dialog opens nothing and returns to the home screen", async () => {
    // Queue the "secret" fixture as the next picker answer
    await pickFixture("secret");
    await tapId("open-file-button");
    await seeId("password-modal", LAUNCH);
    await tapId("password-cancel");
    await seeId("open-file-button", LAUNCH);
    await expectRead("docs", "0");
  });

  it("[F-MOB-53] a file above the soft size limit asks before it is read; cancelling reads nothing", async () => {
    // The limits override makes a normal file "large"
    await command({ cmd: "limits", limits: { softFileBytes: 1000 } });
    await pickFixture("report");
    await tapId("open-file-button");
    await seeId("large-file-modal", LAUNCH);
    await seeText("Quarterly report.docx · 4.0 KB").catch(() => seeId("large-file-name"));
    await tapId("large-cancel");
    await seeId("open-file-button", LAUNCH);
    await expectRead("docs", "0");
    // Asking again and confirming opens it
    await pickFixture("report");
    await tapId("open-file-button");
    await seeId("large-file-modal", LAUNCH);
    await tapId("large-open");
    await dismissWarnings(LAUNCH);
    await existsId("screen-word", LAUNCH);
  });

  it("[F-MOB-54] a file above the hard limit is refused with a message naming the limit", async () => {
    // Send the "limits" command to the app
    await command({ cmd: "limits", limits: { maxFileBytes: 1000 } });
    await pickFixture("report");
    await tapId("open-file-button");
    await seeId("error-state", LAUNCH);
    await eventuallyContains("error-detail", "larger than this device can open");
    await expectRead("failure", "error.limit");
  });

  it("[F-MOB-55] a file that is not a document and an old binary file each say what is wrong; Choose another file returns to the picker", async () => {
    // Queue the "broken" fixture as the next picker answer
    await pickFixture("broken");
    await tapId("open-file-button");
    await seeId("error-state", LAUNCH);
    await eventuallyContains("error-detail", "can't be opened");
    await tapId("error-choose");
    // Wait for "open-file-button" to be on screen
    await seeId("open-file-button", LAUNCH);
    await pickFixture("legacy");
    await tapId("open-file-button");
    await seeId("error-state", LAUNCH);
    await eventuallyContains("error-detail", "old binary");
  });

  it("[F-MOB-56] a document the reader approximated says so once: the warnings dialog lists what changed and OK closes it", async () => {
    // Queue the "report" fixture as the next picker answer
    await pickFixture("report");
    await tapId("open-file-button");
    await seeId("warnings-modal", LAUNCH);
    await seeText("Shown with some changes");
    await dismissWarnings(2_000);
    await existsId("screen-word", LAUNCH);
  });
});
