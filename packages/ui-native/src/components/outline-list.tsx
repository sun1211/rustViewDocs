import { useMemo, useState, type ReactElement } from "react";
import { FlatList, Pressable, TextInput, View } from "react-native";
import type { OutlineItem } from "@viewdocs/core/domain";
import { activeOutlineKey, filterOutline, flattenOutlineRows, type OutlineRow } from "@viewdocs/core/features";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { AppText } from "./app-text.js";

/** Shared empty set of collapsed headings (a filtered outline shows every heading it kept). */
const NO_COLLAPSED: ReadonlySet<string> = new Set();

/** Props of the outline list. */
export interface OutlineListProps {
  readonly items: readonly OutlineItem[];
  readonly loading: boolean;
  /** The page or slide being read: the row of its section is marked. */
  readonly current: number;
  readonly onSelect: (target: OutlineItem["target"]) => void;
}

/** The heading tree with a filter field (design "OutlineTree": levels 1 to 3, indented 16 per level, collapsible). */
export function OutlineList({ items, loading, current, onSelect }: OutlineListProps): ReactElement {
  // Rows are derived from the tree, the collapsed set and the filter; nothing is stored twice
  const theme = useTheme();
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set());
  const [filter, setFilter] = useState("");
  // The filter keeps matching headings and their parents; while filtering, nothing is collapsed so every match is visible
  const filtering = filter.trim() !== "";
  const shown = useMemo(() => filterOutline(items, filter), [items, filter]);
  const rows = useMemo(() => flattenOutlineRows(shown, filtering ? NO_COLLAPSED : collapsed), [shown, filtering, collapsed]);
  const active = activeOutlineKey(rows, current);
  const noMatches = rows.length === 0 && filtering;
  const toggle = (row: OutlineRow): void => {
    // Collapsing or expanding a heading changes only the set of collapsed keys (the set is replaced, never mutated)
    const next = new Set(collapsed);
    if (next.has(row.key)) next.delete(row.key); else next.add(row.key);
    setCollapsed(next);
  };
  // A document with no headings has nothing to filter
  if (rows.length === 0 && !filtering && !loading) {
    return <View style={{ padding: 16 }}><AppText muted testID="outline-empty">{t("ui.outline.empty")}</AppText></View>;
  }
  return (
    <View style={{ flex: 1 }} testID="outline-tree">
      <TextInput
        style={{ margin: 12, minHeight: 40, borderWidth: 1, borderColor: theme.colors.border, borderRadius: theme.radius.md, paddingHorizontal: 12, color: theme.colors.text }}
        value={filter}
        onChangeText={setFilter}
        placeholder={t("ui.outline.filter")}
        placeholderTextColor={theme.colors["text-muted"]}
        accessibilityLabel={t("ui.outline.filter")}
        autoCapitalize="none"
        autoCorrect={false}
        testID="outline-filter"
      />
      {renderNone(noMatches)}
      <FlatList data={rows} keyExtractor={(row) => row.key} extraData={active} renderItem={({ item }) => <OutlineRowView row={item} active={item.key === active} onSelect={onSelect} onToggle={toggle} />} />
    </View>
  );
}

/** "No headings match." when a filter removed everything. */
function renderNone(none: boolean): ReactElement | undefined {
  if (!none) return undefined;
  return <View style={{ padding: 16 }}><AppText muted testID="outline-filter-none">{t("ui.outline.filter-none")}</AppText></View>;
}

/** One heading row: a chevron for headings with children, then the title; the level shows by indentation. */
function OutlineRowView({ row, active, onSelect, onToggle }: { readonly row: OutlineRow; readonly active: boolean; readonly onSelect: (target: OutlineItem["target"]) => void; readonly onToggle: (row: OutlineRow) => void }): ReactElement {
  // The level is shown by indentation, 16 px per level, as in the design
  // The chevron and the title are separate touch targets so expanding never navigates
  const theme = useTheme();
  return (
    <View style={{ flexDirection: "row", alignItems: "center", minHeight: 44, paddingLeft: 8 + (row.level - 1) * 16, backgroundColor: getActiveTint(active, theme.colors["accent-tint"]) }}>
      {renderChevron(row, onToggle, theme.colors["text-muted"])}
      <Pressable accessibilityRole="button" accessibilityLabel={row.title} onPress={() => { onSelect(row.target); }} style={{ flex: 1, minHeight: 44, justifyContent: "center", paddingRight: 12 }} testID="outline-item">
        <AppText variant="ui-label" numberOfLines={2}>{row.title}</AppText>
      </Pressable>
    </View>
  );
}

/** The tint of the current section's row. */
function getActiveTint(active: boolean, tint: string): string {
  if (active) return tint;
  return "transparent";
}

/** The expand and collapse chevron, or a spacer of the same width for headings without children. */
function renderChevron(row: OutlineRow, onToggle: (row: OutlineRow) => void, color: string): ReactElement {
  // Headings without children get a spacer of the same width so titles stay aligned
  if (!row.expandable) return <View style={{ width: 32 }} />;
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={getToggleLabel(row.expanded)} onPress={() => { onToggle(row); }} style={{ width: 32, height: 44, alignItems: "center", justifyContent: "center" }} testID="outline-toggle">
      <Icon name={getChevron(row.expanded)} size={16} color={color} />
    </Pressable>
  );
}

/** The accessible name of the chevron: it collapses an expanded heading and expands a collapsed one. */
function getToggleLabel(expanded: boolean): string {
  if (expanded) return t("ui.outline.collapse");
  return t("ui.outline.expand");
}

/** Down when expanded, right when collapsed. */
function getChevron(expanded: boolean): "down" | "right" {
  if (expanded) return "down";
  return "right";
}
