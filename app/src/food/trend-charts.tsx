import { View } from "react-native";

import { ThemedText } from "@/components/themed-text";
import { shortDate } from "@/plan/format";
import { type ColorToken, useTheme } from "@/theme";

import { shiftDate } from "./format";
import {
  type ChartBar,
  type DailyMark,
  type DayMark,
  type GoalRule,
  TARGET_TOLERANCE,
} from "./goal-days";

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const CELL_HEIGHT = 36;
const WEEK_LABEL_WIDTH = 52;
const CHART_HEIGHT = 120;

/** `Oct 5` for a `YYYY-MM-DD` day. */
function monthDay(date: string): string {
  return shortDate(date).replace(/^\w+, /, "");
}

/** Monday = 0 … Sunday = 6. */
function weekdayIndex(date: string): number {
  return (new Date(`${date}T12:00:00`).getDay() + 6) % 7;
}

type CellLook = { background: ColorToken | null; border: ColorToken | null; text: ColorToken };

const CELL_LOOKS: Record<DailyMark["state"], CellLook> = {
  all: { background: "primary", border: null, text: "onPrimary" },
  some: { background: "pendingContainer", border: null, text: "pending" },
  none: { background: "errorContainer", border: null, text: "error" },
  pending: { background: null, border: "primary", text: "text" },
  empty: { background: null, border: "outline", text: "muted" },
};

function cellText(mark: DailyMark): string {
  switch (mark.state) {
    case "all":
      return "✓";
    case "none":
      return "✕";
    case "empty":
      return "";
    default:
      return `${mark.met}/${mark.total}`;
  }
}

function cellLabel(mark: DailyMark): string {
  const day = shortDate(mark.date);
  switch (mark.state) {
    case "all":
      return `${day}: all ${mark.total} goals met`;
    case "empty":
      return `${day}: nothing logged`;
    case "pending":
      return `${day}, today so far: ${mark.met} of ${mark.total} goals met`;
    default:
      return `${day}: ${mark.met} of ${mark.total} goals met`;
  }
}

/** A Monday-first calendar of the range, one cell per day coloured by goals met. */
export function GoalCalendar({ marks }: { marks: readonly DailyMark[] }) {
  const theme = useTheme();
  if (marks.length === 0) return null;
  const lead = weekdayIndex(marks[0]!.date);
  const byDate = new Map(marks.map((mark) => [mark.date, mark]));
  const firstMonday = shiftDate(marks[0]!.date, -lead);
  const weekCount = Math.ceil((lead + marks.length) / 7);
  const weeks = Array.from({ length: weekCount }, (_, w) => {
    const start = shiftDate(firstMonday, w * 7);
    const cells = WEEKDAYS.map((_weekday, d) => {
      const date = shiftDate(start, d);
      return { date, mark: byDate.get(date) ?? null };
    });
    return { start, cells };
  });
  return (
    <View style={{ gap: theme.spacing.xs }}>
      <View
        style={{ flexDirection: "row", gap: theme.spacing.xs }}
        importantForAccessibility="no-hide-descendants"
        accessibilityElementsHidden
      >
        <View style={{ width: WEEK_LABEL_WIDTH }} />
        {WEEKDAYS.map((weekday) => (
          <ThemedText
            key={weekday}
            variant="label"
            color="muted"
            style={{ flex: 1, textAlign: "center" }}
          >
            {weekday[0]}
          </ThemedText>
        ))}
      </View>
      {weeks.map((week) => (
        <View
          key={week.start}
          style={{ flexDirection: "row", gap: theme.spacing.xs, alignItems: "center" }}
        >
          <ThemedText
            variant="label"
            color="muted"
            style={{ width: WEEK_LABEL_WIDTH }}
            accessibilityLabel={`Week of ${monthDay(week.start)}`}
          >
            {monthDay(week.start)}
          </ThemedText>
          {week.cells.map(({ date, mark }) => {
            if (!mark) return <View key={date} style={{ flex: 1, height: CELL_HEIGHT }} />;
            const look = CELL_LOOKS[mark.state];
            return (
              <View
                key={date}
                accessible
                accessibilityLabel={cellLabel(mark)}
                style={{
                  flex: 1,
                  height: CELL_HEIGHT,
                  borderRadius: theme.spacing.sm,
                  alignItems: "center",
                  justifyContent: "center",
                  backgroundColor: look.background ? theme.colors[look.background] : "transparent",
                  borderWidth: look.border ? (mark.state === "pending" ? 2 : 1) : 0,
                  borderColor: look.border ? theme.colors[look.border] : undefined,
                }}
              >
                <ThemedText variant="label" medium color={look.text}>
                  {cellText(mark)}
                </ThemedText>
              </View>
            );
          })}
        </View>
      ))}
      <View
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          gap: theme.spacing.md,
          marginTop: theme.spacing.xs,
        }}
        importantForAccessibility="no-hide-descendants"
        accessibilityElementsHidden
      >
        <Swatch look={CELL_LOOKS.all} label="All met" />
        <Swatch look={CELL_LOOKS.some} label="Some met" />
        <Swatch look={CELL_LOOKS.none} label="None met" />
        <Swatch look={CELL_LOOKS.empty} label="Not logged" />
      </View>
    </View>
  );
}

function Swatch({ look, label }: { look: CellLook; label: string }) {
  const theme = useTheme();
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: theme.spacing.xs }}>
      <View
        style={{
          width: 14,
          height: 14,
          borderRadius: 4,
          backgroundColor: look.background ? theme.colors[look.background] : "transparent",
          borderWidth: look.border ? 1 : 0,
          borderColor: look.border ? theme.colors[look.border] : undefined,
        }}
      />
      <ThemedText variant="label" color="muted">
        {label}
      </ThemedText>
    </View>
  );
}

const BAR_COLORS: Record<Exclude<DayMark, null>, ColorToken> = {
  met: "primary",
  close: "pending",
  off: "error",
  pending: "outline",
};

/**
 * Bars per day (or week) against the goal: a line at a `floor` goal, a band
 * for a `target` goal's ± range. Bars are coloured met / close / off.
 */
export function GoalBarChart({
  bars,
  goal,
  rule,
  summary,
}: {
  bars: readonly ChartBar[];
  goal: number | null;
  rule: GoalRule;
  /** What a screen reader hears for the whole chart. */
  summary: string;
}) {
  const theme = useTheme();
  const values = bars.flatMap((bar) => (bar.value === null ? [] : [bar.value]));
  const top = Math.max(...values, goal === null ? 0 : goal * (1 + TARGET_TOLERANCE) * 1.1, 1);
  const y = (value: number) => (Math.min(value, top) / top) * CHART_HEIGHT;
  const gap = bars.length > 14 ? 2 : theme.spacing.xs;
  const band =
    goal === null || rule === "floor"
      ? null
      : { low: y(goal * (1 - TARGET_TOLERANCE)), high: y(goal * (1 + TARGET_TOLERANCE)) };
  const first = bars[0];
  const last = bars[bars.length - 1];
  return (
    <View
      accessible
      accessibilityRole="image"
      accessibilityLabel={summary}
      style={{ gap: theme.spacing.xs }}
    >
      <View style={{ height: CHART_HEIGHT, flexDirection: "row", alignItems: "flex-end", gap }}>
        {band ? (
          <View
            style={{
              position: "absolute",
              left: 0,
              right: 0,
              bottom: band.low,
              height: band.high - band.low,
              backgroundColor: theme.colors.container,
            }}
          />
        ) : null}
        {bars.map((bar) => (
          <View
            key={bar.date}
            style={{
              flex: 1,
              height: bar.value === null ? 2 : Math.max(y(bar.value), 2),
              borderTopLeftRadius: 3,
              borderTopRightRadius: 3,
              backgroundColor:
                bar.value === null
                  ? theme.colors.outline
                  : theme.colors[bar.mark ? BAR_COLORS[bar.mark] : "muted"],
              opacity: bar.value === null ? 0.5 : 1,
            }}
          />
        ))}
        {goal !== null ? (
          <View
            style={{
              position: "absolute",
              left: 0,
              right: 0,
              bottom: y(goal) - 1,
              height: 2,
              backgroundColor: theme.colors.text,
            }}
          />
        ) : null}
      </View>
      {first && last ? (
        <View style={{ flexDirection: "row", justifyContent: "space-between" }}>
          <ThemedText variant="label" color="muted">
            {monthDay(first.date)}
          </ThemedText>
          <ThemedText variant="label" color="muted">
            {last.span > 1 ? `Week of ${monthDay(last.date)}` : "Today"}
          </ThemedText>
        </View>
      ) : null}
    </View>
  );
}
