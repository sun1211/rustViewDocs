// Word number formats for list labels and page numbers (w:numFmt, w:pgNumType w:fmt).
// Engine: $WORDCRAFT doc::numbering format_number (reduced: decimal, letters, roman, zero-padded).

/** Roman numerals; above 3999 Word shows digits, which also keeps hostile values from building huge strings. */
const roman = (n: number, lower: boolean): string => {
  // Zero, negatives and values past MMMCMXCIX are shown as digits
  if (n <= 0 || n > 3999) return String(n);
  let out = "";
  for (const [v, s] of [[1000, "M"], [900, "CM"], [500, "D"], [400, "CD"], [100, "C"], [90, "XC"], [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"]] as const) while (n >= v) { out += s; n -= v; }
  return lower ? out.toLowerCase() : out;
};

/** Bijective base-26 letters (a … z, aa …); the length grows with the logarithm, so any value is cheap. */
const letters = (n: number, lower: boolean): string => {
  let s = "";
  for (let k = n; k > 0; k = Math.floor((k - 1) / 26)) s = String.fromCharCode(65 + ((k - 1) % 26)) + s;
  return lower ? s.toLowerCase() : s;
};

/** Formats a list counter or page number in a Word number format. */
export function formatNum(n: number, fmt: string): string {
  // Map the OOXML number format onto a label string
  switch (fmt) {
    case "lowerLetter": return letters(n, true);
    case "upperLetter": return letters(n, false);
    case "lowerRoman": return roman(n, true);
    case "upperRoman": return roman(n, false);
    case "decimalZero": return String(n).padStart(2, "0");
    case "none": return "";
    // Page numbers written as "- 1 -"
    case "numberInDash": return `- ${n} -`;
    // CJK and other systems fall back to decimal digits
    default: return String(n);
  }
}
