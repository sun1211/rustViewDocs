// Performance budgets (architect §11): a long Word document opens at once, any part of it is reachable at once, scrolling
// never blocks a frame for long, only the pages near the viewport exist as elements, and the page being read is drawn before
// any thumbnail. The thresholds are generous (a loaded CI machine runs two or three times slower than a developer's laptop,
// and the real numbers are 5 to 10 times under them); a real regression exceeds them by far.
import { byId, check, count, dismissIfOpen, expectPage, fixtures, goHome, openFile, page, press, suite, test, textOf } from "../lib/harness.mjs";

await suite("Performance", {}, async () => {
  await test("[F-DESK-160] a long Word document (1,500 paragraphs) shows its first page within 2 seconds and says how many pages it has", async () => {
    // 1. Time from the open request to the first page with pixels
    const started = Date.now();
    await openFile(fixtures().long);
    await byId("page-canvas").first().waitFor({ timeout: 30000 });
    const opened = Date.now() - started;
    check(opened < 2000, `first page after ${opened} ms`);
    await dismissIfOpen();
    // 2. The page count is known as soon as the layout is
    const total = Number((await page().locator(".vd-pager__total").textContent()).replace(/\D/g, ""));
    check(total > 60, `${total} pages`);
    check((await textOf("status-bar")).includes(`of ${total}`), "the status bar knows the count too");
  });

  await test("[F-DESK-161] jumping to the end and back shows the target page within 2 seconds", async () => {
    // 1. End goes to the last page; its canvas must have pixels soon after
    await page().locator(".vd-canvas").click({ position: { x: 5, y: 5 } });
    const total = Number((await page().locator(".vd-pager__total").textContent()).replace(/\D/g, ""));
    const t0 = Date.now();
    await press("End");
    await expectPage(total);
    await page().waitForFunction((index) => {
      // The target page's own canvas must hold text (dark pixels), not just exist
      const c = document.querySelector(`[data-testid="page-frame"][data-page="${index}"] canvas`);
      if (!c || c.width < 100) return false;
      const data = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
      for (let i = 0; i < data.length; i += 4) if (data[i] < 100 && data[i + 1] < 100 && data[i + 2] < 100) return true;
      return false;
    }, total - 1, { timeout: 8000 });
    const toEnd = Date.now() - t0;
    check(toEnd < 2000, `jump to the last page took ${toEnd} ms`);
    // 2. And back to the top
    const t1 = Date.now();
    await press("Home");
    await expectPage(1);
    const toTop = Date.now() - t1;
    check(toTop < 2000, `jump back to page 1 took ${toTop} ms`);
  });

  await test("[F-DESK-162] scrolling through the whole document never blocks a frame for long, and memory stays bounded", async () => {
    // 1. Scroll from top to bottom in 60 steps, one per animation frame, keeping the slowest frame
    const result = await page().evaluate(async () => {
      // The scrolling element of the pages; its scrollable length is what the loop walks through
      const viewport = document.querySelector('[data-testid="paged-viewport"]');
      const total = viewport.scrollHeight - viewport.clientHeight;
      let slowest = 0, last = performance.now(), step = 0, mountedMost = 0;
      await new Promise((resolve) => {
        const tick = () => {
          // Frame time since the previous tick, and how many page frames and thumbnails are in the DOM right now
          const now = performance.now();
          slowest = Math.max(slowest, now - last);
          last = now;
          mountedMost = Math.max(mountedMost, document.querySelectorAll('[data-testid="page-frame"]').length);
          // Move one step further down, until the bottom is reached
          viewport.scrollTop = (total * ++step) / 60;
          if (step < 60) requestAnimationFrame(tick); else resolve();
        };
        requestAnimationFrame(tick);
      });
      return { slowest: Math.round(slowest), mountedMost };
    });
    check(result.slowest < 200, `slowest frame while scrolling ${result.slowest} ms`);
    // 2. Only the pages near the viewport are elements, however far the reader went
    check(result.mountedMost <= 12, `at most ${result.mountedMost} page frames were mounted at once`);
    check((await count("thumbnail")) <= 24, `${await count("thumbnail")} thumbnails at the end`);
  });

  await test("[F-DESK-163] search over the whole long document answers within 3 seconds", async () => {
    // 1. A word in every paragraph is the worst case: one match per paragraph, 1,500 in all
    await press("Home");
    const started = Date.now();
    await press("ControlOrMeta+f");
    // 2. Type the word and wait for the count of this query
    await byId("search-input").fill("lorem");
    await page().waitForFunction(() => /^\d+ of \d+$/.test(document.querySelector('[data-testid="search-count"]')?.textContent ?? ""), undefined, { timeout: 15000 });
    const took = Date.now() - started;
    check(took < 3000, `search took ${took} ms`);
    await press("Escape");
    await goHome();
  });

  await test("[F-DESK-164] a normal Word document shows its first page within 1.5 seconds of the request, and before any thumbnail", async () => {
    // 1. Start a clock in the page, and note when the first page canvas and the first thumbnail canvas appear
    await page().evaluate(() => {
      // The observer records the first moment each exists and stops when it has both
      // (the clock lives on the window so that the check after the open can read it)
      window.__clock = { t0: performance.now(), page: undefined, thumb: undefined };
      new MutationObserver((_records, observer) => {
        // Each DOM change: note the first page canvas and the first thumbnail canvas, once each
        const clock = window.__clock;
        const now = performance.now();
        if (clock.page === undefined && document.querySelector('[data-testid="page-canvas"]')) clock.page = now;
        if (clock.thumb === undefined && document.querySelector(".vd-thumb__canvas")) clock.thumb = now;
        // Both seen: nothing more to watch
        if (clock.page !== undefined && clock.thumb !== undefined) observer.disconnect();
      }).observe(document.body, { childList: true, subtree: true });
    });
    // 2. Open the document the way a person does (an 8-page report) and wait until both have appeared
    await openFile(fixtures().report);
    await page().waitForFunction(() => window.__clock.page !== undefined && window.__clock.thumb !== undefined, undefined, { timeout: 15000 });
    const { t0, page: shown, thumb } = await page().evaluate(() => window.__clock);
    // 3. The page is there in time, and nothing background drew before it
    check(shown - t0 < 1500, `the first page appeared after ${Math.round(shown - t0)} ms`);
    check(shown <= thumb, `a thumbnail (${Math.round(thumb - t0)} ms) was drawn before the page (${Math.round(shown - t0)} ms)`);
    await dismissIfOpen();
  });
});
