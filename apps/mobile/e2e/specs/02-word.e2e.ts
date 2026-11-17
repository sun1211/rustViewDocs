// Word documents on a phone (plan MOB-35 `02-word`): pages drawn, scrolling, go-to, the drawer with thumbnails and the outline,
// pinch zoom, links and the More sheet. The fixtures are desktop's: "report" has eight pages, "guide" has headings and links.
import { by, device, element } from "detox";
import { notSeeId, scrollBy, seeDrawnPage, LAUNCH, T, byId, dismissWarnings, existsId, expectLabel, expectRead, launchFresh, openFixture, seeId, seeText, setText, tapId, textOf } from "../support/driver";

// Detox's Android element API has no pinch gesture (no `pinch`, no `pinchWithAngle`), so the pinch case runs on iOS only; on Android
// Jest reports it as skipped (not passed), and the E2E report lists it as not covered there.
const itOnIos = device.getPlatform() === "ios" ? it : it.skip;

describe("word", () => {
  beforeEach(async () => {
    await launchFresh();
    await openFixture("report");
    await existsId("screen-word", LAUNCH);
  });

  it("[F-MOB-24] the first page is drawn and the chip says which page of how many is being read", async () => {
    await seeDrawnPage(LAUNCH);
    await expectLabel("page-indicator", "Page 1 of 8");
    await expectLabel("position-chip", "1 / 8");
  });

  it("[F-MOB-25] scrolling moves the page chip on: after a long scroll the chip no longer says page 1", async () => {
    // Each page is about 1000 layout px tall at the phone's fit-width zoom, so this lands on page 3
    await scrollBy("paged-scroll", 2600);
    // Set up what the step below needs
    const deadline = Date.now() + T;
    let chip = await textOf("position-text");
    while (chip === "1 / 8" && Date.now() < deadline) {
      await new Promise((resolve) => setTimeout(resolve, 250));
      chip = await textOf("position-text");
    }
    expect(chip).not.toBe("1 / 8");
    await seeId("page-indicator");
  });

  it("[F-MOB-26] the page box goes to a page, and an unknown page keeps the box open", async () => {
    // Press "position-chip"
    await tapId("position-chip");
    await seeId("goto-input");
    // A number outside the document does nothing but empty the field
    await setText("goto-input", "99");
    await tapId("goto-go");
    await seeId("goto-modal");
    await setText("goto-input", "4");
    await tapId("goto-go");
    await expectLabel("position-chip", "4 / 8");
  });

  it("[F-MOB-27] the drawer shows page thumbnails; choosing one goes to that page and closes the drawer", async () => {
    await tapId("sidebar-toggle");
    await existsId("drawer");
    await existsId("thumbnail-item");
    // The third thumbnail is page 3
    await element(by.id("thumbnail-item")).atIndex(2).tap();
    await expectLabel("position-chip", "3 / 8");
    await notSeeId("drawer");
  });

  it("[F-MOB-28] the outline lists the headings; choosing one goes to its page", async () => {
    // Start from a wiped app
    await launchFresh();
    await openFixture("guide");
    await existsId("screen-word", LAUNCH);
    await tapId("sidebar-toggle");
    await tapId("tab-outline");
    await seeId("outline-tree");
    await seeText("Method");
    await element(by.text("Method")).atIndex(0).tap();
    // "Method" starts on a new page, so the chip has moved past page 1
    const chip = await textOf("position-text");
    expect(chip.startsWith("1 /")).toBe(false);
  });

  itOnIos("[F-MOB-29] pinching out zooms in: the zoom grows and the page is drawn again at the new scale", async () => {
    // Set up what the step below needs
    const zoomOf = async (): Promise<number> => {
      const attrs = await byId("paged-viewport").getAttributes();
      const label = String(("elements" in attrs ? attrs.elements[0] : attrs)?.label ?? "");
      return Number(label.replace("zoom ", ""));
    };
    const before = await zoomOf();
    await element(by.id("paged-viewport")).pinchWithAngle("outward", "fast", 0);
    // The pinch commits when the fingers lift; the layout follows
    const deadline = Date.now() + T;
    let after = await zoomOf();
    while (after <= before && Date.now() < deadline) {
      await new Promise((resolve) => setTimeout(resolve, 250));
      after = await zoomOf();
    }
    expect(after).toBeGreaterThan(before);
    await seeDrawnPage();
  });

  it("[F-MOB-30] the More sheet changes the paper; reopening it shows the new value", async () => {
    await tapId("more-button");
    await existsId("more-sheet");
    await expectLabel("more-paper", "Paper, White");
    // Choosing a row applies it and closes the sheet; White → Dark
    await tapId("more-paper");
    await tapId("more-button");
    await expectLabel("more-paper", "Paper, Dark");
  });

  it("[F-MOB-31] the properties dialog names the file and its page count, and closing the file returns to the home screen", async () => {
    // Press "file-chip"
    await tapId("file-chip");
    await seeId("info-modal");
    await seeText("Quarterly report.docx");
    await tapId("info-close-file");
    await seeId("open-file-button", LAUNCH);
    await expectRead("docs", "0");
  });

  it("[F-MOB-32] a link in the document asks before opening, shows its address, and opens it in the browser only after Open link", async () => {
    await launchFresh();
    await openFixture("guide");
    await existsId("screen-word", LAUNCH);
    await dismissWarnings(2_000);
    // The first link of the guide is "web page"
    await element(by.id("page-link")).atIndex(0).tap();
    await seeId("link-modal");
    await seeText("https://example.com/guide");
    // Cancelling opens nothing
    await tapId("link-cancel");
    await expectRead("url-count", "0");
    await element(by.id("page-link")).atIndex(0).tap();
    await tapId("link-open");
    await expectRead("opened-url", "https://example.com/guide");
  });
});
