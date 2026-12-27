# Reads each file named on standard input with JSON.parse and answers with one line: "accept" and the value as JSON,
# "refuse", or "limit" where the language and not the text is the reason.
require "json"

# The parser accepts comments. Outside of strings, JSON has no solidus.
STRING = /"(?:[^"\\]|\\.)*"/m

# The parser has a limit of 100 levels, and without one it overflows the stack.
LEVELS = 10_000

def answer(path)
  text = File.binread(path).force_encoding(Encoding::UTF_8)
  return "refuse" unless text.valid_encoding?

  begin
    value = JSON.parse(text, max_nesting: LEVELS)
  rescue JSON::NestingError
    return "limit"
  rescue JSON::ParserError
    return "refuse"
  end
  return "refuse" if text.gsub(STRING, "").include?("/")

  begin
    "accept #{JSON.generate(value, max_nesting: LEVELS)}"
  rescue JSON::GeneratorError => error
    # An escape of a low surrogate alone is read as bytes that are not UTF-8, and a number past the range of a double as
    # an infinity.
    error.message.include?("utf-8") ? "refuse" : "limit"
  end
end

$stdin.each_line(chomp: true) { |path| $stdout.puts(answer(path)) }
