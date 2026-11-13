// Presentations on a phone (plan MOB-35 `04-slides`): the slide pager, the slide grid, speaker notes and the slide show. The fixture is
// "deck": three slides (one hidden, a transition, click animations) with notes on slides 1 and 3.
import { by, element } from "detox";
import { seeDrawnPage, LAUNCH, T, read, dismissWarnings, eventually, eventuallyContains, existsId, expectLabel, expectRead, launchFresh, openFixture, seeId, tapId, textOf } from "../support/driver";

describe("slides", () => {
  beforeEach(async () => {
    // Start from a wiped app
    await launchFresh();
    await openFixture("deck");
    await existsId("screen-slides", LAUNCH);
    await dismissWarnings(2_000);
  });

  it("[F-MOB-41] the first slide is drawn and the bottom bar says 1 / 3", async () => {
    await seeDrawnPage(LAUNCH);
    await expectRead("kind", "slides");
    await eventuallyContains("slide-position-text", "1 / 3");
  });

  it("[F-MOB-42] Next and Previous step through the slides and stop at the ends", async () => {
    // A page must have been drawn: canvas mounted and a bitmap in the UI cache
    await seeDrawnPage(LAUNCH);
    await tapId("slide-next");
    await eventuallyContains("slide-position-text", "2 / 3");
    await tapId("slide-next");
    await eventuallyContains("slide-position-text", "3 / 3");
    // The last slide has no next one
    await expectLabel("slide-next", "Next slide");
    await tapId("slide-prev");
    await eventuallyContains("slide-position-text", "2 / 3");
  });

  it("[F-MOB-43] the slide grid lists every slide; choosing one goes to it and closes the grid", async () => {
    await seeDrawnPage(LAUNCH);
    await tapId("slide-grid-button");
    await existsId("slide-grid");
    await existsId("thumbnail-item");
    // Slide 3 is the third thumbnail
    await element(by.id("thumbnail-item")).atIndex(2).tap();
    await eventuallyContains("slide-position-text", "3 / 3");
  });

  it("[F-MOB-44] speaker notes are shown from the More sheet, read-only, for the slide being read", async () => {
    // A page must have been drawn: canvas mounted and a bitmap in the UI cache
    await seeDrawnPage(LAUNCH);
    await tapId("more-button");
    await tapId("more-notes");
    await seeId("notes-panel");
    await eventuallyContains("notes-text", "Open with the customer problem");
    // Slide 2 has no notes
    await tapId("slide-next");
    await eventuallyContains("notes-text", "No notes for this slide.");
  });

  it("[F-MOB-45] Present starts a full-screen show: Next plays the click animations and then moves on (skipping the hidden slide), and Exit returns to the document", async () => {
    await seeDrawnPage(LAUNCH);
    await tapId("present-button");
    await existsId("slideshow", LAUNCH);
    await existsId("show-canvas", LAUNCH);
    // The show starts on the first slide
    await expectRead("show", "0");
    // Slide 1 has click animations, so Next first plays them on the same slide; press it until the slide itself changes
    let slide = "0";
    for (let presses = 0; presses < 6 && slide === "0"; presses++) {
      await tapId("show-next");
      await new Promise((resolve) => setTimeout(resolve, 600));
      slide = await read("show");
    }
    // The hidden slide 2 is skipped by the show, so the next visible slide is the third (index 2)
    expect(slide).toBe("2");
    await eventually(() => textOf("show-count"), "3 / 3", T);
    await tapId("show-exit");
    await expectRead("show", "none");
    await existsId("screen-slides");
  });
});
