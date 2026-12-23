import type { Token } from "@/lib/shiki";

/** A line's tokens, or its text while there are none. Colours are in `code-view.css`. */
export function ColouredLine({
  text,
  tokens,
}: {
  text: string;
  tokens?: Token[];
}) {
  if (!tokens) {
    return text;
  }
  return tokens.map((token, index) => (
    <span
      className="code-token"
      // oxlint-disable-next-line react/no-array-index-key -- a line's tokens never move
      key={index}
      style={token.style}
    >
      {token.text}
    </span>
  ));
}
