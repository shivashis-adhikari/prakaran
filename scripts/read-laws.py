# /// script
# requires-python = ">=3.11"
# dependencies = ["pymupdf", "fonttools"]
# ///
"""Turn the PDFs in data/laws into data/laws.json: every Act and rule, split into sections.

uv run scripts/read-laws.py
"""

import json
import logging
import re
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from nepali_pdf import FontBook, Reader  # noqa: E402

DATA = Path("data/laws")
logging.getLogger("fontTools").setLevel(logging.ERROR)  # half the fonts have a bad date
DIGITS = str.maketrans("०१२३४५६७८९", "0123456789")
# १३५, २६घ, २६घ१, २४घ१क. Some lack the full stop, or have a comma for it.
SUFFIX = r"(?:([क-ह]{1,2}(?:[०-९0-9][क-ह]?)?)(?=\s*[.।,]|\s))"
SECTION = re.compile(rf"^([०-९0-9]{{1,3}})(?:[.।]?{SUFFIX}|\s{SUFFIX}(?=\s*[.।,]))?\s*([.।,]?)\s*(\S.*)$")
# आयुर्वेद चिकित्सा परिषद् ऐन has दफा ४.१ where the others have a subsection.
DOTTED = re.compile(rf"^([०-९0-9]{{1,2}}\.[०-९0-9]{{1,2}})(?:{SUFFIX})?(?!\.[०-९0-9])()\s*([.।,]?)\s*(\S.*)$")
HEADING = re.compile(r"^(.{2,130}?)\s*(?::|ः(?=[\s(–—-]|$)|।?\s*[–—-](?=\s*\([१1]\)))[-–—\s]*(.*)$")
# फौजदारी कसूर (सजाय निर्धारण तथा कार्यान्वयन) ऐन, २०७४ and others leave the colon out before "(१)".
BARE = re.compile(r"^([^।:“\"]{4,110}?)\s+(\([१1]\)\s.*)$")
CHAPTER = re.compile(r"^(?:परिच्छेद|भाग|खण्ड)\s*[-–—:]?\s*([०-९0-9]+(?:\s?[क-ह])?)\s*$")
FOOTER = re.compile(r"^(?:www[., ]+\S+|[०-९0-9]{1,4})$")
OPENING = re.compile(r"^(?:[१1]\.)?[१1]\s*[.।,]?\s*(?:संक्षिप्त|सं?क्षेप|सङ्क्षिप्त|संविधान मूल कानून|लघु)")
COUNTED = re.compile(r"^(?:वटा|जना|दिन|वर्ष|प्रतिशत|हजार|लाख|को|मा|ले|बाट|देखि|र|वा|साल|सालको|गते)(?=\s|$)")
SCHEDULE = re.compile(r"^अनुसूची\s*[-–—]?\s*[०-९0-9]*\s*$")
YEAR = re.compile(r"[,\s(]*(२०[०-९]{2}|20\d\d)\)?\s*$")


# Amended words carry a mark, and a note at the foot of the page says which Act amended them.
# Most marks come from a symbol font. The rest are any odd sign (™, €, β, +), known by the note that starts with it.
BY = "(?:द्वारा|दारा|द्धारा|द्बारा|द्दारा|व्दारा|बाट)"
DONE = "(?:संशोध|थप|खारेज|झिक|हटा|राखि|सारि|रूपान्तर|हेरफेर)"
SYMBOL = "[\ue000-\uf8ff]"
SIGN = r"(?:र्\u200d|[^\s\u0900-\u097fA-Za-z0-9\u2010-\u201f()\[\]\"'.,:;/-])"
SAME = "(?:[^।]|।(?=[०-९0-9]))"  # dates are written २०७३।११।२३
MARKED = re.compile(rf"{SAME}{{0,240}}(?:संशोधन|सूचना|ऐन|अध्यादेश){SAME}{{0,120}}{BY}\s*{DONE}[^।]{{0,30}}।?\s*$")
# Without its mark a note is recognised by its wording alone.
NOTE = re.compile(
    rf"^{SAME}{{0,200}}?(?:संश\S*?|संसो\S*?|सूचना|(?:ऐन|अध्यादेश)\s*,?\s*[०-९0-9]{{2,4}})\s*{BY}\s*"
    r"(?:संशोधित|संशोधन|थप|थपिएको|खारेज|झिकिएको|हेरफेर)(?:\s*(?:गरिएको|भएको))?\s*।?\s*$"
)
NOTE_OPENS = re.compile(rf"^(?:\S+ ){{0,6}}?(?:केही नेपाल|मिति [०-९0-9]+।|(?:पहिलो|दोस्रो|तेस्रो|चौथो) संश){SAME}*$")


def without_notes(lines):
    signs = {m[0] for _, _, t in lines if (m := re.match(SIGN, t)) and (t == m[0] or MARKED.match(t[m.end() :]))}
    if not any(re.match(rf"\uf03a\s*{MARKED.pattern}", t) for _, _, t in lines):
        lines = [(x, y, t.replace("\uf03a", ":")) for x, y, t in lines]  # the colon of the same symbol font
    mark = f"(?:{'|'.join([SYMBOL, *map(re.escape, signs)])})"
    out, i = [], 0
    while i < len(lines):
        x, y, t = lines[i]
        after = lines[i + 1][2] if i + 1 < len(lines) else ""
        bare = re.sub(rf"^(?:{mark}|\s)+", "", t)
        marked = bare != t.lstrip()
        if (marked and MARKED.match(bare)) or (len(bare) < 200 and NOTE.match(bare)):
            i += 1
            continue
        if len(bare) < 160 and (
            marked
            and "संशोधन" in bare
            and MARKED.match(f"{bare} {after}")
            or NOTE_OPENS.match(bare)
            and NOTE.match(f"{bare} {after}")
        ):
            i += 2
            continue
        t = re.sub(rf"\s*{mark}+\s*", " ", t).strip()
        if t:
            out.append((x, y, t))
        i += 1
    return out


def nepali_digits(s: str) -> str:
    """Some fonts give 3 for ३ in the middle of a number. English words keep their digits."""
    return re.sub(
        r"(?<![A-Za-z0-9])[0-9]+(?![A-Za-z0-9])", lambda m: m[0].translate(str.maketrans("0123456789", "०१२३४५६७८९")), s
    )


def learn(paths: list[str]) -> dict:
    """First pass: collect what every glyph outline means from the PDFs that still say."""
    book = FontBook()
    for path in paths:
        try:
            Reader(Path(path).read_bytes(), book).learn()
        except Exception as e:
            print(f"{path}: {e}", file=sys.stderr)
    return book.meaning


_book = FontBook()


def _start(meaning: dict) -> None:
    _book.meaning = meaning


def read(item: tuple[str, dict]) -> dict | None:
    page, entry = item
    try:
        reader = Reader((DATA / entry["file"]).read_bytes(), _book)
        lines = [(x, y, t) for n in range(len(reader.doc)) for x, y, t in reader.lines(n)]
    except Exception as e:
        print(f"{entry['title']}: {e}", file=sys.stderr)
        return None
    lines = without_notes([(x, y, t) for x, y, t in lines if not FOOTER.match(t)])
    total = reader.known + reader.unknown
    title = re.sub(r"\s+", " ", entry["title"]).strip()
    year = YEAR.search(title)
    return {
        "title": YEAR.sub("", title).strip(" ,") if year else title,
        "year": int(year[1].translate(DIGITS)) if year else None,
        "kind": entry["kind"], "volume": entry["volume"], "page": entry["page"], "pdf": entry["pdf"],
        "certain": round(reader.known / total, 4) if total else 0.0,
        **split(lines),
    }  # fmt: skip


LETTERS = "कखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसह"


def order(label: str) -> tuple[int, ...]:
    """२६ < २६क < २६घ < २६घ१ < २७"""
    number, rest = re.match(r"([\d.]+)(.*)", label).groups()
    return (
        *map(int, number.split(".")),
        *(int(c) if c.isdigit() else LETTERS.index(c) if c in LETTERS else ord(c) for c in rest),
    )


def starts(lines: list[str]) -> dict[int, tuple[str, str, str, int]]:
    """Which lines open a section: line -> label, heading, rest, how many more lines the heading ran on to.

    Numbered lists and stray years look like sections too, and a number can be missing or misread. So every line that
    could open one gets a score, and the best run of rising numbers wins.
    """
    pattern = DOTTED if any(re.match(r"[१1]\.[१1]\s*संक्षिप्त", t) for t in lines) else SECTION
    found, listed = [], {}
    for i, t in enumerate(lines):
        if not (m := pattern.match(t)):
            continue
        number, letters, stop, rest = m[1].translate(DIGITS), (m[2] or m[3] or "").translate(DIGITS), m[4], m[5]
        if not letters and number.isdigit():
            listed.setdefault(int(number), []).append(i)
        if number == "0" or re.match(r"\.?[०-९0-9]", rest) or (not stop and COUNTED.match(rest)):
            continue
        after = next(
            (k for k in (1, 2) if any(SECTION.match(t) or CLAUSE.match(t) for t in lines[i + k : i + k + 1])), 3
        )
        if heading := HEADING.match(rest):
            score, (head, body), wraps = 3.0, heading.groups(), 0
        elif re.match(r"^[.…\s]{3,}", rest):
            score, head, body, wraps = 1.5, "", rest, 0  # repealed
        elif found_at := next(
            (
                (k, h)
                for k in range(1, after)
                if (h := HEADING.match(" ".join([rest, *lines[i + 1 : i + 1 + k]]))) and len(h[1]) >= len(rest.strip())
            ),
            None,
        ):
            wraps, heading = found_at
            score, (head, body) = 2.2, heading.groups()
        elif heading := BARE.match(rest):
            score, (head, body), wraps = 2.0, heading.groups(), 0
        else:
            score, head, body, wraps = 0.6, "", rest, 0
        if not stop:
            score -= 1
        if score > 0:
            found.append((i, order(number + letters), number + letters, score, head.strip(" ।–-"), body.strip(), wraps))

    best: list[tuple[float, int]] = []
    for j, (at, place, _, score, *_) in enumerate(found):
        top = (score - 1.2 * (place[0] - 1), -1)
        # The 16th item of a list follows a 15th. So does section 16, but that 15 is a section.
        items = [n for n in listed.get(place[0] - 1, []) if n < at] if score < 1 else []
        for k in range(j):
            before, lower = found[k][0], found[k][1]
            if lower < place and not any(n > before for n in items):
                gap = min(30, max(0, place[0] - lower[0] - 1))
                top = max(top, (best[k][0] + score - 1.2 * gap, k))
        best.append(top)
    out = {}
    j = max(range(len(best)), key=lambda j: best[j][0], default=-1)
    while j >= 0:
        i, _, label, _, *rest = found[j]
        out[i] = (label, *rest)
        j = best[j][1]
    return out


def split(lines) -> dict:
    # Amending Acts are listed first, numbered like sections. The Act itself starts at its short title.
    lines = [t for _, _, t in lines]
    opening = [i for i, t in enumerate(lines) if OPENING.match(t)]
    preamble = lines[: opening[-1]] if opening else []
    lines = lines[opening[-1] :] if opening else lines
    first = 0 if opening else next(iter(sorted(starts(lines))), len(lines))
    end = next((i for i, t in enumerate(lines) if i > first and SCHEDULE.match(t)), len(lines))
    opens = starts(lines[:end])
    schedules = lines[end:]
    sections: list[dict] = []
    chapter, chapter_no, want_title = "", None, False
    wraps = 0
    for i, t in enumerate(lines[:end]):
        if wraps:
            wraps -= 1
            continue
        if m := CHAPTER.match(t):
            chapter_no, chapter, want_title = m[1].translate(DIGITS), "", True
            continue
        if i in opens:
            label, head, body, wraps = opens[i]
            sections.append({"no": label, "title": head, "lines": [body] if body else [],
                             "chapter": nepali_digits(f"परिच्छेद {chapter_no}: {chapter}") if chapter_no else ""})  # fmt: skip
            want_title = False
            continue
        if want_title and len(t) < 90:
            chapter, want_title = t, False
            continue
        want_title = False
        (sections[-1]["lines"] if sections else preamble).append(t)
    notes = []
    for s in sections:
        s["text"], note = without_remarks(join(s.pop("lines")), s is sections[-1])
        notes.append(note)
    return {
        "preamble": join(preamble),
        "sections": sections,
        "schedules": "\n".join(filter(None, [join(schedules), *notes])),
    }


# "द्रष्टव्य: … द्वारा रूपान्तर भएका शब्दहरू: “श्री ५ को सरकार” को सट्टा “नेपाल सरकार”।" is the publisher's, not the Act's.
REMARK = re.compile(
    r"(?:(?:^|(?<=[\s।]))[-–_‐१\s]*द्रष्टव्य(?=[^“\"]{0,400}?(?:संशोधन|पान्तर|लागू भएको|प्रारम्भ भएको)|\s*[:ः][-–\s]*[“\"][^“”\"]{3,60}[”\"] को सट्टा हाल)"
    r"|(?:(?<=\n)|(?<=।)\s|(?<=।।)\s)[^।\n]{0,160}(?:द्वारा|बमोजिम)\s+[रु][ूु]?ु?पान्तर\S*\s+(?:भए|गरि)\S*\s+श[ब्व]\S+)"
)
INSTEAD = re.compile(r"को\s*सट्टा(?:मा)?\s*[“”\"][^“”\"]*[“”\"]\s*।?")


def without_remarks(text: str, last: bool) -> tuple[str, str]:
    if not (m := REMARK.search(text)):
        return text, ""
    if last:
        end = len(text)
    elif swaps := list(INSTEAD.finditer(text, m.start())):
        end = swaps[-1].end()  # at the foot of a page, with the section going on after it
    else:
        return text, ""
    return " ".join(filter(None, [text[: m.start()].rstrip(" \n-–_‐"), text[end:].strip()])), text[
        m.start() : end
    ].strip(" \n-–_‐")


CLAUSE = re.compile(r"^(?:\([०-९0-9क-ह]{1,3}\)|[\"“]|तर\s|स्पष्टीकरण|द्रष्टव्य|प्रतिबन्धात्मक)")


def join(lines: list[str]) -> str:
    """PDF lines end at the margin. Only a new clause starts a new line of ours."""
    out: list[str] = []
    for t in lines:
        if out and not CLAUSE.match(t):
            out[-1] += " " + t
        else:
            out.append(t)
    return whole(nepali_digits("\n".join(re.sub(r"\s+", " ", x).strip() for x in out)))


def whole(text: str) -> str:
    """ "सङ् घीय", "अड् डा" and "सञचालन" are one word each. No word ends in these letters, as one does in "परिषद् र"."""
    text = re.sub(r"(ङ्|ञ्|[खगघचछझठडढणथधपफबभयवशष]्|ट्(?= [टठ])) (?=[क-ह])", r"\1", text)
    return re.sub(r"ञ(?=[चछजझ])", "ञ्", text)


def main() -> None:
    index = json.loads((DATA / "index.json").read_text())
    todo = [(k, v) for k, v in index.items() if v["file"]]
    files = sorted({str(DATA / v["file"]) for _, v in todo})
    with ProcessPoolExecutor() as pool:
        meaning: dict = {}
        for part in pool.map(learn, [files[i::16] for i in range(16)]):
            for shape, text in part.items():
                meaning.setdefault(shape, text)
    print(f"{len(meaning)} glyph shapes known")
    with ProcessPoolExecutor(initializer=_start, initargs=(meaning,)) as pool:
        laws = [x for x in pool.map(read, todo, chunksize=4) if x]
    Path("data/laws.json").write_text(json.dumps(laws, ensure_ascii=False))
    good = sum(x["certain"] > 0.995 for x in laws)
    print(f"{len(laws)} laws, {sum(len(x['sections']) for x in laws)} sections, {good} read without doubt")


if __name__ == "__main__":
    main()
