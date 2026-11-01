import { buildOutlineTree, findInText, outOfRange, type DocumentInfo, type FindHit, type OutlineItem, type SlideInfo, type SlidesHandle, type TextMeasurer } from "@viewdocs/core";
import { HeuristicMeasurer } from "../measure.js";
import { renderSlide, type Deck, type SlideRender } from "./pptx.js";

export function slidesHandle(deck: Deck, opts: { measurer?: TextMeasurer }): SlidesHandle {
  const measurer = opts.measurer ?? new HeuristicMeasurer();
  // Rendered slides are cached (up to 64) because scenes, links and hit tests share one render
  const cache = new Map<number, SlideRender>();
  const render = (i: number): SlideRender => {
    // Reject bad slide indexes
    if (!Number.isInteger(i) || i < 0 || i >= deck.slides.length) throw outOfRange("Slide", i);
    let r = cache.get(i);
    if (!r) {
      // Render lazily on first use
      r = renderSlide(deck, i, measurer);
      cache.set(i, r);
      // Evict the oldest render to bound memory
      if (cache.size > 64) cache.delete(cache.keys().next().value!);
    }
    return r;
  };
  const def = (i: number) => {
    const d = deck.slides[i];
    if (!d) throw outOfRange("Slide", i);
    return d;
  };

  return {
    kind: "slides",
    slideCount: deck.slides.length,
    slideSize: deck.size,
    slideInfo(i): SlideInfo { const d = def(i); return { title: d.title, hidden: d.hidden, notes: d.notes, section: d.section, transition: d.transition }; },
    clickCount: (i) => def(i).clicks,
    renderScene: (i) => render(i).scene,
    links: (i) => render(i).links,
    textRuns: (i) => render(i).runs,
    hitTest(i, x, y) {
      const shapes = render(i).shapes;
      // Hit test from the top-most shape downward (reverse z-order)
      for (let k = shapes.length - 1; k >= 0; k--) {
        const s = shapes[k]!;
        if (x >= s.rect.x && x <= s.rect.x + s.rect.w && y >= s.rect.y && y <= s.rect.y + s.rect.h) return { shapeId: s.shapeId, link: s.link };
      }
      return null;
    },
    outline(): OutlineItem[] {
      const slideItem = (index: number): OutlineItem => ({ title: deck.slides[index]!.title ?? `Slide ${index + 1}`, index, level: 2, children: [] });
      // With sections, slides are grouped under their section names
      if (deck.sections.length) {
        return deck.sections.map((s) => ({ title: s.name, index: s.slides[0] ?? 0, level: 1, children: s.slides.map(slideItem) }));
      }
      // Without sections: a flat list of slide titles
      return buildOutlineTree(deck.slides.map((s, index) => ({ title: s.title ?? `Slide ${index + 1}`, level: 1, index })));
    },
    find(query): FindHit[] {
      const hits: FindHit[] = [];
      // Find searches the text lines of every slide (rendering each lazily)
      deck.slides.forEach((_s, index) => {
        for (const run of render(index).runs) {
          // Match rectangles are placed proportionally inside the line
          for (const at of findInText(run.text, query)) {
            const f = (n: number) => (run.text.length ? n / run.text.length : 0);
            hits.push({ index, text: run.text.slice(at, at + query.length), rect: { x: run.rect.x + run.rect.w * f(at), y: run.rect.y, w: run.rect.w * f(query.trim().length), h: run.rect.h } });
          }
        }
      });
      return hits;
    },
    plainText: () => deck.slides.map((s, i) => `--- Slide ${i + 1} ---\n${s.text}`).join("\n"),
    info(): DocumentInfo { return { kind: "slides", title: deck.title, author: deck.author, warnings: deck.warnings, missingFonts: [] }; },
    dispose() { cache.clear(); },
  };
}
