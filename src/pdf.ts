import { getDocument, GlobalWorkerOptions } from "pdfjs-dist/legacy/build/pdf.min.mjs";
import worker from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";
import type { PdfPiece } from "./types.ts";

GlobalWorkerOptions.workerSrc = worker;
const MOST_PAGES = 400;

/** The text on each page and the font it's set in, which is how Preeti is told from English. The engine does the rest. */
export async function readPages(data: ArrayBuffer): Promise<PdfPiece[][]> {
  const task = getDocument({ data: new Uint8Array(data), disableFontFace: true, verbosity: 0 });
  try {
    const file = await task.promise;
    if (file.numPages > MOST_PAGES) throw "long"; // part of a draft must not pass for all of it
    const pages: PdfPiece[][] = [];
    for (let n = 1; n <= file.numPages; n++) {
      const page = await file.getPage(n);
      await page.getOperatorList(); // loads the fonts, so their names are known
      const { items } = await page.getTextContent();
      const nameOf = (font: string) =>
        page.commonObjs.has(font) ? ((page.commonObjs.get(font) as { name?: string } | null)?.name ?? "") : "";
      pages.push(
        items.flatMap((i) =>
          "str" in i ? { text: i.str, font: nameOf(i.fontName), y: Math.round(i.transform[5]), end: i.hasEOL } : [],
        ),
      );
      page.cleanup();
    }
    return pages;
  } catch (e) {
    throw e === "long" ? e : "broken";
  } finally {
    void task.destroy();
  }
}
