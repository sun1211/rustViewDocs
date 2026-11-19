import { useEffect, type ReactElement } from "react";
import { Pressable, TextInput, View, type TextInputInstance } from "react-native";
import { useInstanceRef } from "../logic/use-instance-ref.js";
import type { SearchState } from "@viewdocs/react";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";
import { IconButton } from "./icon-button.js";

/** Props of the find bar. */
export interface SearchBarProps {
  readonly search: SearchState;
  readonly onClose: () => void;
  /** Where the current hit is, for sheets ("in Sheet2"); undefined for paged documents. */
  readonly where?: string | undefined;
}

/** The phone find bar under the top bar (design "MobileSearchBar"): field, "3 of 17", previous, next, close; 44 px targets. */
export function SearchBar({ search, onClose, where }: SearchBarProps): ReactElement {
  // The buttons stay in place and are disabled with no hits, so the bar never changes width while typing
  // The row holds the field, the count and the three buttons; suggestions hang below it
  // Pressing the keyboard Search key steps to the next hit, like Enter on desktop
  const theme = useTheme();
  const input = useInstanceRef<TextInputInstance>();
  // The field takes focus when the bar opens
  useEffect(() => { input.current()?.focus(); }, [input]);
  return (
    <View style={{ minHeight: theme.size.searchbar + 4, flexDirection: "row", alignItems: "center", gap: theme.space[1], paddingHorizontal: theme.space[2], backgroundColor: theme.colors.topbar, borderBottomWidth: 1, borderBottomColor: theme.colors.border }} testID="search-bar">
      <TextInput
        ref={input.ref}
        style={{ flex: 1, minHeight: 40, borderWidth: 1, borderColor: theme.colors.border, borderRadius: theme.radius.pill, backgroundColor: theme.colors.sidebar, paddingHorizontal: 14, color: theme.colors.text }}
        value={search.query}
        onChangeText={search.setQuery}
        onSubmitEditing={search.next}
        placeholder={t("ui.search.placeholder")}
        placeholderTextColor={theme.colors["text-muted"]}
        accessibilityLabel={t("ui.search.label")}
        returnKeyType="search"
        autoCapitalize="none"
        autoCorrect={false}
        testID="search-input"
      />
      <AppText variant="ui-small" tone={getCountTone(search)} testID="search-count">{getCountText(search, where)}</AppText>
      <IconButton icon="up" label={t("ui.search.previous")} onPress={search.previous} disabled={search.total === 0} testID="search-prev" />
      <IconButton icon="down" label={t("ui.search.next")} onPress={search.next} disabled={search.total === 0} testID="search-next" />
      <IconButton icon="close" label={t("ui.search.close")} onPress={onClose} testID="search-close" />
      {renderSuggestions(search)}
    </View>
  );
}

/** "3 of 17", "No results" or nothing while the query is empty. */
function getCountText(search: SearchState, where: string | undefined): string {
  // Nothing is said while the query is empty or a search is still running; a finished empty search says so
  if (search.query.trim() === "" || search.searching) return "";
  if (search.total === 0) return t("ui.search.none");
  const base = t("ui.search.count", { current: Math.max(1, search.position + 1), total: search.total });
  if (where) return `${base} ${where}`;
  return base;
}

/** "No results" is danger text. */
function getCountTone(search: SearchState): "danger" | undefined {
  if (search.query.trim() !== "" && !search.searching && search.total === 0) return "danger";
  return undefined;
}

/** "Did you mean": the document's own words that are close to what was typed; pressing one runs it. */
function renderSuggestions(search: SearchState): ReactElement | undefined {
  // Suggestions come from the document's own words (core), so pressing one always finds something
  // They overlay the document just under the bar instead of pushing it down
  if (search.suggestions.length === 0) return undefined;
  return (
    <View style={{ position: "absolute", left: 0, right: 0, top: "100%", flexDirection: "row", flexWrap: "wrap", gap: 8, padding: 8 }} testID="search-suggestions">
      <AppText variant="ui-small" muted>{t("ui.search.suggest")}</AppText>
      {search.suggestions.map((word) => (
        <Pressable key={word} accessibilityRole="button" accessibilityLabel={word} onPress={() => { search.setQuery(word); }} testID="search-suggestion">
          <AppText variant="ui-small" tone="accent">{word}</AppText>
        </Pressable>
      ))}
    </View>
  );
}
