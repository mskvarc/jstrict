// Reads each file named on standard input with JSON.parse and answers with one line: "accept" and the value as JSON,
// "refuse", or "limit" where the language and not the text is the reason.
import { readFileSync, writeSync } from "node:fs";

// TextDecoder replaces bad bytes and drops a byte order mark unless it is told otherwise.
const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
// JSON.parse accepts an escape of half a surrogate pair, and JSON.stringify writes such a half as an escape again.
const loneSurrogate = /(?<!\\)(?:\\\\)*\\ud[89a-f]/;

function answer(path) {
  let value;
  try {
    value = JSON.parse(decoder.decode(readFileSync(path)));
  } catch (error) {
    return error instanceof RangeError ? "limit" : "refuse";
  }
  let text;
  try {
    // A number past the range of a double is read as an infinity, which would be written as null.
    text = JSON.stringify(value, (_, item) => {
      if (item === Infinity || item === -Infinity) throw new RangeError("a number past the range of a double");
      return item;
    });
  } catch {
    return "limit";
  }
  return loneSurrogate.test(text) ? "refuse" : `accept ${text}`;
}

for (const path of readFileSync(0, "utf8").split("\n").filter(Boolean)) {
  const line = Buffer.from(answer(path) + "\n");
  for (let written = 0; written < line.length; ) {
    try {
      written += writeSync(1, line, written);
    } catch (error) {
      // The reader of the pipe is slower.
      if (error.code !== "EAGAIN") throw error;
    }
  }
}
