// Reads each line of standard input, which is a text as a JSON string, with encoding/json/jsontext and answers with one line:
// "accept", the JSON Pointer of its error as a JSON string, or "limit" where the language and not the text is the reason.
package main

import (
	"bufio"
	"encoding/json"
	"encoding/json/jsontext"
	"errors"
	"io"
	"os"
	"strings"
)

func answer(text string) string {
	// It would refuse a duplicate key too.
	decoder := jsontext.NewDecoder(strings.NewReader(text), jsontext.AllowDuplicateNames(true))
	_, err := decoder.ReadValue()
	if err == nil {
		if _, err = decoder.ReadToken(); err == io.EOF {
			return "accept"
		}
	}
	if err == nil {
		// Another token stands behind the value.
		return `""`
	}
	if strings.Contains(err.Error(), "exceeded max depth") {
		return "limit"
	}
	var syntax *jsontext.SyntacticError
	if !errors.As(err, &syntax) {
		// The text is empty, or ends in the middle of the value.
		return `""`
	}
	pointer, err := json.Marshal(string(syntax.JSONPointer))
	if err != nil {
		panic(err)
	}
	return string(pointer)
}

func main() {
	texts := bufio.NewScanner(os.Stdin)
	texts.Buffer(nil, 1<<30)
	output := bufio.NewWriter(os.Stdout)
	defer output.Flush()
	for texts.Scan() {
		var text string
		if err := json.Unmarshal(texts.Bytes(), &text); err != nil {
			panic(err)
		}
		output.WriteString(answer(text))
		output.WriteByte('\n')
	}
}
