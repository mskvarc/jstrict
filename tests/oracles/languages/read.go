// Reads each file named on standard input with encoding/json and answers with one line: "accept" and the value as JSON,
// "refuse", or "limit" where the language and not the text is the reason.
package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"io"
	"os"
	"regexp"
	"strings"
	"unicode/utf8"
)

// replacement matches U+FFFD, written as itself or as an escape.
var replacement = regexp.MustCompile(`(?i)\x{FFFD}|\\ufffd`)

func answer(path string) []byte {
	data, err := os.ReadFile(path)
	if err != nil {
		panic(err)
	}
	// The decoder puts U+FFFD in the place of bytes that are not UTF-8.
	if !utf8.Valid(data) {
		return []byte("refuse")
	}
	decoder := json.NewDecoder(bytes.NewReader(data))
	decoder.UseNumber()
	var value any
	if err := decoder.Decode(&value); err != nil {
		if strings.Contains(err.Error(), "exceeded max depth") {
			return []byte("limit")
		}
		return []byte("refuse")
	}
	if _, err := decoder.Token(); err != io.EOF {
		return []byte("refuse")
	}
	var text bytes.Buffer
	encoder := json.NewEncoder(&text)
	encoder.SetEscapeHTML(false)
	if err := encoder.Encode(value); err != nil {
		return []byte("limit")
	}
	// It does the same with an escape of half a surrogate pair. A member that is there twice is dropped, so only more of
	// them say something.
	if len(replacement.FindAll(text.Bytes(), -1)) > len(replacement.FindAll(data, -1)) {
		return []byte("refuse")
	}
	return append([]byte("accept "), bytes.TrimRight(text.Bytes(), "\n")...)
}

func main() {
	paths := bufio.NewScanner(os.Stdin)
	output := bufio.NewWriter(os.Stdout)
	defer output.Flush()
	for paths.Scan() {
		output.Write(answer(paths.Text()))
		output.WriteByte('\n')
	}
}
