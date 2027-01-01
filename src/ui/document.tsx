import { Scroll, Text, View, type TextStyle, type ViewRef } from "nsh";
import { instant } from "./motion";

export interface Paragraph {
  isCentered: boolean;
  isAtEnd: boolean;
  indent: number;
  isItem: boolean;
  runs: {
    text: string;
    isBold: boolean;
    isItalic: boolean;
    isUnderlined: boolean;
    size?: number | null;
    color?: string | null;
    link?: string | null;
  }[];
}

/** A long text with its own look, such as a license. */
export function Document(props: {
  paragraphs: Paragraph[];
  label?: string;
  hasBorder?: boolean;
  textStyle?: TextStyle;
  testID?: string;
  ref?: (node: ViewRef) => void;
  onFocus?: () => void;
  onLink: (link: string) => void;
}) {
  /** Lines are as high as the largest letters in them need. */
  const lineHeight = (paragraph: Paragraph) =>
    Math.max(Number(props.textStyle?.fontSize ?? 12), ...paragraph.runs.map((run) => run.size ?? 0)) * 1.35;
  return (
    <View
      class={`flex-1 overflow-hidden transition-colors ${instant} ${
        props.hasBorder === false ? "" : "rounded-(--radius-card) border border-transparent bg-card py-2 focus-within:border-input"
      }`}
    >
      <Scroll
        ref={props.ref}
        testID={props.testID}
        class="flex-1"
        contentClass="px-3"
        focusable
        accessibilityLabel={props.label}
        onFocus={props.onFocus}
      >
        <View selectable>
          <Each of={props.paragraphs} key={(_paragraph: Paragraph, index: number) => index}>
            {(paragraph) => (
              <Text
                class="text-foreground"
                style={{
                  ...props.textStyle,
                  // A license may be in another language than the installer.
                  writingDirection: "auto",
                  textAlign: paragraph().isCentered ? "center" : paragraph().isAtEnd ? "right" : "auto",
                  lineHeight: lineHeight(paragraph()),
                  marginLeft: paragraph().indent,
                }}
              >
                {paragraph().isItem ? "•  " : paragraph().runs.length === 0 ? "\u00a0" : ""}
                <Each of={paragraph().runs} key={(_run: Paragraph["runs"][number], index: number) => index}>
                  {(run) => (
                    <Text
                      onPress={run().link ? () => props.onLink(run().link ?? "") : undefined}
                      class={run().link ? "text-link" : ""}
                      style={{
                        fontWeight: run().isBold ? "600" : "400",
                        fontStyle: run().isItalic ? "italic" : "normal",
                        textDecorationLine: run().isUnderlined || run().link ? "underline" : "none",
                        ...(run().size ? { fontSize: run().size ?? undefined } : {}),
                        ...(run().color && !run().link ? { color: run().color ?? undefined } : {}),
                      }}
                    >
                      {run().text}
                    </Text>
                  )}
                </Each>
              </Text>
            )}
          </Each>
        </View>
      </Scroll>
    </View>
  );
}
