import { useState, type ReactElement } from "react";
import { TextInput } from "react-native";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { Button } from "./button.js";
import { CardModal } from "./card-modal.js";

/** Props of the go-to box. */
export interface GoToDialogProps {
  readonly noun: "page" | "slide" | "cell";
  readonly initial: string;
  /** Returns false for input that names nothing (the field is cleared and the box stays); true closes it. */
  readonly onSubmit: (text: string) => boolean;
  readonly onClose: () => void;
}

/** A small box with one field and a primary Go (design "GoToPopover"); Excel accepts `D25` or `Sheet2!B3`. */
export function GoToDialog({ noun, initial, onSubmit, onClose }: GoToDialogProps): ReactElement {
  // Uppercase suggestions help with cell references like B7; numbers are unaffected
  // The field starts with the current page selected so typing replaces it
  // Enter and the Go button take the same path, so the keyboard and the button cannot disagree
  // A number pad is enough for pages and slides; cells need letters
  const theme = useTheme();
  const [text, setText] = useState(initial);
  const submit = (): void => {
    // A reference that names nothing keeps the box open and empties the field, so the user can type again
    if (onSubmit(text)) return;
    setText("");
  };
  return (
    <CardModal
      title={t(`ui.goto.${noun}`)}
      onRequestClose={onClose}
      testID="goto-modal"
      actions={(
        <>
          <Button label={t("ui.cancel")} onPress={onClose} testID="goto-cancel" />
          <Button label={t("ui.goto.go")} primary onPress={submit} testID="goto-go" />
        </>
      )}
    >
      <TextInput
        style={{ minHeight: 44, borderWidth: 1, borderColor: theme.colors["border-strong"], borderRadius: theme.radius.sm, paddingHorizontal: 12, color: theme.colors.text }}
        value={text}
        onChangeText={setText}
        onSubmitEditing={submit}
        autoFocus
        selectTextOnFocus
        autoCapitalize="characters"
        autoCorrect={false}
        keyboardType={getKeyboard(noun)}
        placeholder={t(`ui.goto.${noun}-placeholder`)}
        placeholderTextColor={theme.colors["text-muted"]}
        accessibilityLabel={t(`ui.goto.${noun}`)}
        testID="goto-input"
      />
    </CardModal>
  );
}

/** Pages and slides are numbers; cells are references with letters. */
function getKeyboard(noun: GoToDialogProps["noun"]): "number-pad" | "default" {
  if (noun === "cell") return "default";
  return "number-pad";
}
