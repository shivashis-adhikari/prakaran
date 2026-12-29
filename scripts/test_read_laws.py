# /// script
# requires-python = ">=3.11"
# dependencies = ["pymupdf", "fonttools"]
# ///
"""uv run scripts/test_read_laws.py"""

import importlib.util
from pathlib import Path

spec = importlib.util.spec_from_file_location("read_laws", Path(__file__).with_name("read-laws.py"))
laws = importlib.util.module_from_spec(spec)
spec.loader.exec_module(laws)


def read(text: str) -> dict:
    return laws.split(laws.without_notes([(0, 0, t) for t in text.strip().splitlines()]))


def numbers(text: str) -> list[str]:
    return [s["no"] for s in read(text)["sections"]]


ACT = "१. संक्षिप्त नाम: यस ऐनको नाम जग्गा ऐन रहेको छ।\n"

# no full stop, a comma, a mark in front, a digit from the wrong script, letters and digits after the number
assert numbers(ACT + "२ परिभाषा: यस ऐनमा,–\n३, कोष: कोष रहनेछ।\n™४. बैठक: बैठक बस्नेछ।\n™ पहिलो संशोधनद्वारा थप।\n5. म्याद: एक वर्ष।\n५क. थप म्याद: एक महिना।\n५क१. फेरि: हुँदैन।") == [
    "1", "2", "3", "4", "5", "5क", "5क1"]  # fmt: skip
# a repealed chapter leaves a gap, and what follows it is still there
assert numbers(ACT + "२. परिभाषा: यस ऐनमा,–\nपरिच्छेद–२\n.............\nपरिच्छेद–३\n९. सजाय: कैद हुनेछ।\n१०. पुनरावेदन: गर्न सकिनेछ।\n११. नियम: बनाउन सकिनेछ।\n१२. बचाउ: भएको मानिनेछ।\n१३. खारेजी: खारेज गरिएको छ।") == [
    "1", "2", "9", "10", "11", "12", "13"]  # fmt: skip
# a list inside a section is not more sections
assert numbers(
    ACT
    + "२. कागजात: देहायका कागजात राखिनेछ।\n१. जग्गाको नक्सा,\n२. दर्ता किताब,\n३. कर्मचारीको सिटरोल,\n३. नियम: बनाउन सकिनेछ।"
) == ["1", "2", "3"]
assert numbers(ACT + "२. कोष: कोष रहनेछ।\n२.१ कोषको रकम बैङ्कमा राखिनेछ।\n२.२ रकम खर्च गर्न सकिनेछ।\n३. लेखा: राखिनेछ।") == [
    "1",
    "2",
    "3",
]

# notes at the foot of the page are not law, with or without their mark
law = read(
    ACT + "२. म्याद: एक वर्षभित्र\nपहिलो संशोधनद्वारा थप ।\nकेही नेपाल ऐन संशोधन\nगर्ने ऐन, २०७२ द्वारा संशोधित ।\nउजुर गर्नु पर्नेछ।"
)
assert law["sections"][1]["text"] == "एक वर्षभित्र उजुर गर्नु पर्नेछ।"
# a heading can run on to the next line
law = read(ACT + "२. बचत तथा ऋणको मुख्य कारोबार गर्ने संस्थाको अनुगमन तथा\nसुपरिवेक्षण: (१) अनुगमन गरिनेछ।")
assert (law["sections"][1]["title"], law["sections"][1]["text"]) == (
    "बचत तथा ऋणको मुख्य कारोबार गर्ने संस्थाको अनुगमन तथा सुपरिवेक्षण",
    "(१) अनुगमन गरिनेछ।",
)
# or to the next two, or have no colon
law = read(
    ACT
    + "२. हुलाक वस्तु चोरी गर्ने,\nहिनामिना गर्ने वा\nनष्ट गर्नेलाई सजाय: कैद हुनेछ।\n३. आयोगको काम (१) आयोगले काम गर्नेछ।\n४. परिभाषाः- यस ऐनमा,–"
)
assert [(s["title"], s["text"]) for s in law["sections"][1:]] == [
    ("हुलाक वस्तु चोरी गर्ने, हिनामिना गर्ने वा नष्ट गर्नेलाई सजाय", "कैद हुनेछ।"), ("आयोगको काम", "(१) आयोगले काम गर्नेछ।"), ("परिभाषा", "यस ऐनमा,–")]  # fmt: skip
law = read(ACT + "२. फर्मले कसुर गरेको मानिने\n: कुनै फर्मले कसुर गरेमा मुख्य व्यक्तिलाई सजाय हुनेछ।")
assert law["sections"][1]["title"] == "फर्मले कसुर गरेको मानिने"
# the publisher's remarks are kept, but not as part of a section
REMARK = (
    "द्रष्टव्यः (१) केही नेपाल कानून संशोधन गर्ने ऐन, २०६३ द्वारा रूपान्तर भएका शब्दहरू :-\n“श्री ५ को सरकार” को सट्टा “नेपाल सरकार” ।"
)
law = read(ACT + f"२. कोष: कोषमा रहेको\n{REMARK}\nरकम खर्च गरिनेछ।\n३. नियम: बनाउन सकिनेछ ।\n-----------\n{REMARK}")
assert [s["text"] for s in law["sections"][1:]] == ["कोषमा रहेको रकम खर्च गरिनेछ।", "बनाउन सकिनेछ ।"], law
assert law["schedules"].count("द्रष्टव्य") == 2
assert laws.whole("सङ् घीय अड् डाको सञचालन परिषद् गठन") == "सङ्घीय अड्डाको सञ्चालन परिषद् गठन"


def drawn(*rows: str) -> list[str]:
    """Rows of "x0-x1 text | x0-x1 text". The text is as drawn, so no ि."""
    cells = [
        (y * 20.0, *map(float, c.split(" ", 1)[0].split("-")), c.split(" ", 1)[1])
        for y, r in enumerate(rows)
        for c in r.split(" | ")
    ]
    return [t for _, _, t in nepali_pdf._assemble(cells)]


nepali_pdf = laws.sys.modules["nepali_pdf"]
# two columns are read one after the other, a hyphen isn't a column
assert drawn("199-219 (ख) | 230-346 पचास हजारभन्दा | 374-379 - | 384-505 चार वा पाँच", "230-352 बढी एक लाखसम्म | 384-442 वर्षसम्म कैद", "199-217 (ग) | 230-300 अन्य") == [
    "(ख) पचास हजारभन्दा बढी एक लाखसम्म - चार वा पाँच वर्षसम्म कैद", "(ग) अन्य"]  # fmt: skip
assert drawn("199-219 (ग) | 230-346 ऐनको अनुसूची | 346-350 - | 350-505 ५ मा भएको", "230-300 उद्योग,") == [
    "(ग) ऐनको अनुसूची-५ मा भएको",
    "उद्योग,",
]
