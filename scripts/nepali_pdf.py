"""Read Nepali PDFs that Word made, exactly.

Official Acts are published as PDFs whose text layer is wrong: Word records one Unicode value per glyph and
gets it wrong for conjuncts and reordered vowels, so "नेपाल" copies out as "िेपाल". The glyph numbers are right,
and older versions of Word embed the font's own shaping tables. This module runs those tables backwards.

Newer versions leave the tables out. What was learned from one document can still read
another, by comparing outlines (see FontBook).
"""

import io
import json
import re
from functools import lru_cache
from pathlib import Path

import pymupdf
from fontTools.ttLib import TTFont

REPH = "\ue000"  # र् drawn above the cluster it comes before
CONSONANT = "[\u0915-\u0939\u0958-\u095f]"
_MARKS = "ािीुूृॄॅेैॉोौंँः"


# Preeti draws Nepali over ASCII codes. Its letters wait in a private plane until the line is joined,
# because one syllable is often split between two runs.
_TYPED = 0x100000
_PREETI = json.loads((Path(__file__).parent.parent / "engine/data/preeti.json").read_text())
_REORDER = [(re.compile(a), re.sub(r"\$(\d)", r"\\\1", b)) for a, b in _PREETI["reorder"]]
_DIGITS = dict(zip("0123456789", "०१२३४५६७८९", strict=True))


def _legacy(font: str):
    name = re.sub(r"[^a-z]", "", font.split("+")[-1].lower())
    if re.match(r"preeti|kantipur|himall|himalb", name):
        return lambda c: c if c == " " else chr(_TYPED + ord(c))
    if re.match(r"fontasy|himalaya|pcsnepali", name):
        return lambda c: _DIGITS.get(c, c)  # the Commission uses these for numbers only
    return None


def _typed(m: re.Match) -> str:
    s = "".join(_PREETI["letters"].get(c, c) for c in (chr(ord(x) - _TYPED) for x in m[0]))
    for pattern, to in _REORDER:
        s = pattern.sub(to, s)
    return s


class GlyphMap:
    """glyph number -> the characters it stands for, in the order they are drawn."""

    def __init__(self, data: bytes):
        font = TTFont(io.BytesIO(data), lazy=True)
        self.shapes = _shapes(font)
        order = font.getGlyphOrder()
        number = {name: i for i, name in enumerate(order)}
        self.text: dict[int, str] = {}
        for code, name in (font.getBestCmap() or {}).items():
            if number[name] not in self.text or code >= 0x0900:
                self.text[number[name]] = chr(code)  # Kalimati draws 3 and ३ with one glyph
        self.fallback = {g: t for g, t in self.text.items() if g not in self.shapes}  # spaces and the like
        self.shaped = "GSUB" in font
        if self.shaped:
            self._invert(font["GSUB"].table, number)

    def _invert(self, gsub, number) -> None:
        tags: dict[int, set[str]] = {}
        for record in gsub.FeatureList.FeatureRecord:
            for index in record.Feature.LookupListIndex:
                tags.setdefault(index, set()).add(record.FeatureTag)
        rules: list[tuple[list[int], int, set[str]]] = []
        for index, lookup in enumerate(gsub.LookupList.Lookup):
            why = tags.get(index, set())
            for sub in lookup.SubTable:
                sub = getattr(sub, "ExtSubTable", sub)
                if hasattr(sub, "mapping") and sub.LookupType == 1:
                    rules += [([number[a]], number[b], why) for a, b in sub.mapping.items()]
                elif hasattr(sub, "ligatures"):
                    for first, ligs in sub.ligatures.items():
                        for lig in ligs:
                            parts = [number[first], *(number[c] for c in lig.Component)]
                            rules.append((parts, number[lig.LigGlyph], why))
        # shapes are built from other shapes, so go round until nothing new turns up
        changed = True
        while changed:
            changed = False
            for parts, result, why in rules:
                if result in self.text or any(p not in self.text for p in parts):
                    continue
                text = "".join(self.text[p] for p in parts)
                if sorted(text) == ["र", "्"]:
                    # the same two letters make the hook above a cluster and the stroke below one
                    text = REPH if "rphf" in why else "्र" if why & {"blwf", "rkrf", "vatu"} else text
                self.text[result] = text
                changed = True


def _shapes(font) -> dict[int, bytes]:
    """Outline of every glyph the subset kept, to tell whether two subsets come from the same font."""
    if "glyf" not in font:
        return {}
    glyf, order = font["glyf"], font.getGlyphOrder()
    out = {}
    for i, name in enumerate(order):
        g = glyf[name]
        if g.numberOfContours:
            points, _, flags = g.getCoordinates(glyf)
            out[i] = bytes(str(list(points)), "ascii")
    return out


class FontBook:
    """What each glyph outline means, learned from subsets that kept their tables."""

    def __init__(self):
        self.meaning: dict[bytes, str] = {}
        self._seen: set[int] = set()

    def learn(self, m: GlyphMap) -> None:
        key = hash(frozenset(m.shapes.values()))
        if key in self._seen:
            return
        self._seen.add(key)
        for g, shape in m.shapes.items():
            if g in m.text and g not in m.fallback:
                self.meaning.setdefault(shape, m.text[g])

    def read(self, m: GlyphMap) -> None:
        """Fill in a subset without tables, glyph by glyph. Outlines never seen stay unknown."""
        m.text = {g: self.meaning[shape] for g, shape in m.shapes.items() if shape in self.meaning}
        m.text |= {g: t for g, t in m.fallback.items() if g not in m.text}


_CLUSTER = rf"(?:{CONSONANT}\u093c?\u094d[\u200d\u200c]?)*(?:{CONSONANT}\u093c?|[\u0905-\u0914])(?:\u094d\u0930)?"
_EARLY_I = re.compile(rf"ि({REPH}?)({_CLUSTER})")
_LATE_REPH = re.compile(rf"({_CLUSTER})([{_MARKS}]*){REPH}([{_MARKS}]*)")


def logical(drawn: str) -> str:
    """Drawn order to written order: ि goes after its cluster, reph goes before."""
    out = _EARLY_I.sub(r"\2ि\1", drawn)
    out = _LATE_REPH.sub(r"र्\1\2\3", out)
    out = out.replace("ाे", "ो").replace("ाै", "ौ").replace("अा", "आ").replace("अो", "ओ").replace("एे", "ऐ")
    return re.sub(r"([ंँ])([ािीुूृेैोौ])", r"\2\1", out)


class Reader:
    def __init__(self, data: bytes, book: FontBook | None = None):
        self.book = book or FontBook()
        self.doc = pymupdf.open(stream=data, filetype="pdf")
        self.unknown = 0  # glyphs with no meaning found
        self.known = 0

    @lru_cache(maxsize=None)
    def _font(self, xref: int) -> GlyphMap | None:
        _, ext, kind, data = self.doc.extract_font(xref)
        if ext not in ("ttf", "otf") or not data:
            return None
        try:
            return GlyphMap(data)
        except Exception:  # damaged subset; the caller falls back to the text layer
            return None

    def learn(self) -> None:
        for page in self.doc:
            for xref, _, kind, *_ in page.get_fonts(full=True):
                if kind == "Type0" and (m := self._font(xref)) and m.shaped:
                    self.book.learn(m)

    def lines(self, page_number: int) -> list[tuple[float, float, str]]:
        """(x, y, text) for each drawn line, top to bottom."""
        page = self.doc[page_number]
        fonts: dict[str, list[tuple[str, int]]] = {}
        for xref, _, kind, base, *_ in page.get_fonts(full=True):
            fonts.setdefault(base.split("+")[-1], []).append((kind, xref))
        runs: list[tuple[float, float, float, str]] = []
        for span in page.get_texttrace():
            glyphs = self._pick(fonts.get(span["font"].split("+")[-1], []))
            legacy = _legacy(span["font"])
            drawn, start, edge = "", None, None
            cells = [c for c in span["chars"] if c[1] >= 0]
            for (code, gid, origin, box), after in zip(cells, [*cells[1:], None], strict=True):
                start = origin if start is None else start
                if edge is not None and origin[0] - edge > 3 and not drawn.endswith(" "):
                    drawn += " "
                edge = max(edge or 0, box[2])
                if legacy:
                    text = legacy(chr(code))
                elif glyphs and gid in glyphs.text:
                    text = glyphs.text[gid]
                    self.known += 1
                else:
                    text = chr(code)
                    self.unknown += "\u0900" <= text <= "\u097f"
                if text == " " and after and after[2][0] - origin[0] < 1:
                    continue  # a joiner drawn with the space glyph: the pen doesn't move
                drawn += text
            if start is not None:
                runs.append((round(start[1], 1), start[0], edge, drawn))
        return _assemble(runs)

    def _pick(self, choices) -> GlyphMap | None:
        for kind, xref in sorted(choices, key=lambda c: c[0] != "Type0"):
            if kind == "Type0" and (m := self._font(xref)):
                if m.shaped:
                    self.book.learn(m)
                else:
                    self.book.read(m)
                return m
        return None


def _in_columns(rows):
    """A list can be set in two columns, each wrapping by itself:
        (ख)  पचास हजार रुपैयाँभन्दा  -  छ महिनादेखि एक
             बढी एक लाख रुपैयाँसम्म      वर्षसम्म कैद
    Such rows become one, the left cell first."""
    out, table = [], None
    for y, cells in rows:
        cells = sorted(cells, key=lambda c: c[0])
        solid = [c for c in cells if c[2].strip()]
        if table and solid:
            mark, left, dash, right, last = table
            far = [c for c in solid if c[0] >= dash[0]]
            near = [c for c in solid if c[0] < dash[0]]
            if (
                near
                and abs(near[0][0] - left[0][0]) < 3
                and near[-1][1] < dash[1]
                and (not far or abs(far[0][0] - right[0][0]) < 3)
                and y - last < 30
            ):
                gap = (dash[0], dash[0], " ")
                left = [*left, gap, *(c for c in cells if near[0][0] <= c[0] < dash[0])]
                right = [*right, gap, *(c for c in cells if c[0] >= far[0][0])] if far else right
                out[-1][1] = [mark, (mark[1], mark[1], " "), *left, gap, dash, gap, *right]
                table = mark, left, dash, right, y
                continue
        table = None
        dashes = [i for i, c in enumerate(solid) if c[2].strip() in ("-", "–")]
        if len(dashes) == 1 and re.fullmatch(r"\(.{1,3}\)", solid[0][2].strip()) and 1 < dashes[0] < len(solid) - 1:
            i = dashes[0]
            edge = solid[i - 1][1] - (6 if solid[i - 1][2].endswith(" ") else 0)
            if solid[i][0] - edge > 5:  # अनुसूची–५ is a hyphen
                at = lambda c: cells.index(c)  # noqa: E731
                table = solid[0], cells[at(solid[1]) : at(solid[i])], solid[i], cells[at(solid[i + 1]) :], y
        out.append([y, cells])
    return out


def _assemble(runs) -> list[tuple[float, float, str]]:
    """Join runs into lines. Within a run the drawing order is kept: a vowel sign's box can start left of the
    letter it follows, so sorting characters by position would misplace it."""
    rows: list[list] = []
    for y, x0, x1, text in sorted(runs, key=lambda r: r[0]):
        if rows and abs(rows[-1][0] - y) < 4:
            rows[-1][1].append((x0, x1, text))
        else:
            rows.append([y, [(x0, x1, text)]])
    out = []
    for y, cells in _in_columns(rows):
        drawn, edge = "", None
        last = None
        for x0, x1, text in cells:
            if last and text == last[1] and abs(x0 - last[0]) < 2:
                continue  # drawn twice, a hair apart, to look bold
            last = (x0, text)
            if edge is not None and x0 - edge > 3 and not drawn.endswith(" "):
                drawn += " "
            drawn += text
            edge = max(edge or x1, x1)
        line = re.sub(r" +", " ", re.sub("[\U00100000-\U0010ffff]+", _typed, logical(drawn))).strip()
        if line:
            out.append((cells[0][0], y, line))
    return out
