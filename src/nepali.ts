const DIGITS = "०१२३४५६७८९";
export const toNepaliDigits = (s: string | number) => String(s).replace(/\d/g, (d) => DIGITS[+d]!);
export const toAsciiDigits = (s: string) => s.replace(/[०-९]/g, (d) => String(DIGITS.indexOf(d)));

/** Finds the text in any of its usual spellings: नजिर or नजीर, सम्बन्ध or संबन्ध. */
export const loose = (text: string) =>
  new RegExp(
    text
      .replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
      .replace(/[िी]/g, "[िी]")
      .replace(/[ुू]/g, "[ुू]")
      .replace(/[शषस]/g, "[शषस]")
      .replace(/[बव]/g, "[बव]")
      .replace(/(?:ङ्|ञ्|ण्|न्|म्|ं)(?=[क-ह[])/g, "(?:ङ्|ञ्|ण्|न्|म्|ं)")
      .replace(/\s+/g, "[\\s-]*"),
    "gi",
  );
