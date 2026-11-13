// PDF, vector art, designs and the text formats open on the same paged screen (plan MOB-35 `05-other-kinds`, ADR 0021 to 0024).
import { seeDrawnPage, LAUNCH, dismissWarnings, existsId, expectRead, launchFresh, openFixture } from "../support/driver";

describe("other document kinds", () => {
  beforeEach(async () => {
    await launchFresh();
  });

  it("[F-MOB-46] a PDF opens and its first page is drawn", async () => {
    // Open the "manual" fixture the way a picked file opens
    await openFixture("manual");
    await existsId("screen-pdf", LAUNCH);
    await seeDrawnPage(LAUNCH);
    await expectRead("kind", "pdf");
  });

  it("[F-MOB-47] a vector art file opens and its artboard is drawn", async () => {
    // Open the "poster" fixture the way a picked file opens
    await openFixture("poster");
    await existsId("screen-vector", LAUNCH);
    await seeDrawnPage(LAUNCH);
    await expectRead("kind", "vector");
  });

  it("[F-MOB-48] an interface design opens and its first screen is drawn", async () => {
    // Open the "design" fixture the way a picked file opens
    await openFixture("design");
    await existsId("screen-design", LAUNCH);
    await dismissWarnings(2_000);
    await seeDrawnPage(LAUNCH);
    await expectRead("kind", "design");
  });

  it("[F-MOB-49] a plain text file opens as a document and a Markdown file draws its heading", async () => {
    // Open the "text" fixture the way a picked file opens
    // Open the "text" fixture the way a picked file opens
    await openFixture("text");
    await existsId("screen-word", LAUNCH);
    await seeDrawnPage(LAUNCH);
    await expectRead("kind", "word");
    await openFixture("markdown");
    await expectRead("active", "Readme.md");
    await seeDrawnPage(LAUNCH);
  });

  it("[F-MOB-50] a file whose extension lies is routed by its content: a workbook saved as .docx opens as a sheet", async () => {
    await openFixture("renamed");
    await existsId("screen-sheet", LAUNCH);
    await expectRead("kind", "sheet");
  });
});
