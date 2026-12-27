// Reads each line of standard input, which is a text as a JSON string, and answers with one line: the canonical form of the
// text as a JSON string, "refuse", or "limit" where the language and not the text is the reason.
//
// RFC 8785 section 3.2.2 takes the texts of strings and numbers from JSON.stringify, and section 3.2.3 sorts keys by their
// UTF-16 code units, which is what sort does here.
import { readFileSync } from "node:fs";

function canonical(value) {
  if (Array.isArray(value)) {
    return `[${value.map(canonical).join(",")}]`;
  }
  if (value !== null && typeof value === "object") {
    const members = Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`);
    return `{${members.join(",")}}`;
  }
  return JSON.stringify(value);
}

function answer(text) {
  let value;
  try {
    value = JSON.parse(text);
  } catch (error) {
    return error instanceof RangeError ? "limit" : "refuse";
  }
  try {
    return JSON.stringify(canonical(value));
  } catch {
    return "limit";
  }
}

// The module readline would also end a line at U+2028, which a string of JSON can hold.
const lines = readFileSync(0, "utf8").split("\n").slice(0, -1);
process.stdout.write(lines.map((line) => `${answer(JSON.parse(line))}\n`).join(""));
