import * as m from "@/paraglide/messages";

/** Asked once per browser: friends send more than once. */
const NAME_KEY = "tessera-sender-name";

export function rememberedName(): string {
  return localStorage.getItem(NAME_KEY) ?? "";
}

/** Keeps it for the next time, and gives it as it is to be sent. */
export function rememberName(name: string): string | undefined {
  const trimmed = name.trim();
  localStorage.setItem(NAME_KEY, trimmed);
  return trimmed || undefined;
}

/** Who a visitor says they are, beside the files they send. */
export function SenderName({
  name,
  onChange,
}: {
  name: string;
  onChange: (name: string) => void;
}) {
  return (
    <label
      className="flex items-center justify-between gap-4 text-sm"
      htmlFor="sender-name"
    >
      <span className="shrink-0">{m.request_your_name()}</span>
      {/* 16px on a phone: iOS zooms the page into anything smaller */}
      <input
        autoComplete="name"
        className="h-9 min-w-0 flex-1 rounded-lg bg-transparent px-2.5 text-right text-base outline-none transition-colors placeholder:text-muted-foreground hover:bg-tile/60 focus:bg-tile sm:text-sm"
        id="sender-name"
        maxLength={64}
        onChange={(event) => onChange(event.target.value)}
        placeholder={m.request_optional()}
        value={name}
      />
    </label>
  );
}
