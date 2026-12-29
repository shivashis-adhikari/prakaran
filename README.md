# Prakaran

A desktop app for looking up Nepali law. It has 10,545 Supreme Court decisions (ने.का.प. 2015 to 2082 BS) and 373 laws, and it works offline.

![Asking a question, searching decisions and checking a draft](docs/demo.gif)

Ask it something in Nepali or English and you get the sections and decisions that answer it, with a warning on the ones that were overruled or rest on an old law. Typing `guthi sampatti` finds गुठी सम्पत्ति too.

It also checks drafts. Give it a Word file or PDF and it looks up every citation and compares every quotation with the judgment, word by word. In the demo it catches a पर्दैन where the court wrote पर्छ, and a decision cited to the wrong year.

Then there are the small tools: time limits, court fees, BS/AD dates, Preeti to Unicode, and one that finds which judgment a quotation came from.

You can connect an AI service in Settings if you want answers written out in sentences. Everything else works without one.

## Download

Get it from the [releases page](https://github.com/shivashis-adhikari/prakaran/releases/latest). The decisions and laws are included.

- Mac (macOS 14 or later): the `.dmg`
- Windows: the `.exe`
- Linux: the `.deb` or the `.AppImage`

I haven't paid Apple or Microsoft to vouch for the app, so you'll get a warning the first time. On a Mac, go to System Settings > Privacy & Security and click Open Anyway. On Windows, click More info, then Run anyway.

## Running it from source

You need Rust, Node 24 and [whatever Tauri needs](https://tauri.app/start/prerequisites/) on your system.

The decisions and laws are too big for git. Download [library.db](https://github.com/shivashis-adhikari/prakaran/releases/download/library/library.db) (283 MB), put it in a folder called `data`, then:

```bash
npm install
npm run dev
```

`npm test` runs the tests and `npm run pack` makes an installer.

## Building the library yourself

This one needs [uv](https://docs.astral.sh/uv/) too. The downloads are slow on purpose, to go easy on two small government sites. You can stop and carry on later.

```bash
cargo run --release --bin library -- fetch   # decisions, from nkp.gov.np
node scripts/fetch-laws.ts                   # laws, from lawcommission.gov.np
uv run scripts/read-laws.py
npm run library
```

## Before you rely on it

- It only knows decisions published in ने.का.प., so no High Courts and not every Supreme Court case.
- It works out "overruled" from what later judgments say, and it can miss one or get it wrong. Open the decision and read it.
- The laws are the Law Commission's copies. Check the amendment date at the top.
- BS dates are exact up to 2083. After that the calendar isn't out yet.

Judgments and laws are public documents under section 4 of the Copyright Act, 2059.
