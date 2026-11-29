import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Pressable, View } from "react-native";

import type { FoodTrendsResponse } from "@/api";
import { Card } from "@/components/card";
import { LoadFailed } from "@/components/load-failed";
import { Progress } from "@/components/progress";
import { Section } from "@/components/section";
import { TabScreen } from "@/components/tab-screen";
import { ThemedText } from "@/components/themed-text";
import { useKeptData } from "@/components/use-kept-data";
import { messageForLoad, useAuthErrorRoute, useProfileSession } from "@/connection";
import { plural, rangeText, TREND_RANGES, type TrendRange } from "@/fitness/format";
import { useTheme } from "@/theme";

import {
  allGoalsSummary,
  chartBars,
  DAILY_BAR_LIMIT,
  dailyMarks,
  finishedAverage,
  type GoalTrack,
  goalTracks,
  type Nutrient,
  NUTRIENTS,
  rangeDays,
  type RangeDay,
  ruleText,
} from "./goal-days";
import { GoalBarChart, GoalCalendar } from "./trend-charts";

/** Nutrition › Trends: which days met each goal, as a calendar and per-nutrient bar charts. */
export function FoodTrendsScreen() {
  const session = useProfileSession();
  return <ProfileFoodTrends key={session.scope} />;
}

function ProfileFoodTrends() {
  const theme = useTheme();
  const { client, scope } = useProfileSession();
  const [days, setDays] = useState<TrendRange>(28);
  const query = useQuery({
    queryKey: ["food-trends", scope, days],
    queryFn: () => client.foodTrends(days),
    placeholderData: keepPreviousData,
    retry: false,
  });
  const authError = useAuthErrorRoute([query.error]);
  const trends = useKeptData(query.data);
  return (
    <TabScreen screen="food-trends" onRefresh={() => query.refetch()}>
      <View accessibilityRole="radiogroup" style={{ flexDirection: "row", gap: theme.spacing.sm }}>
        {TREND_RANGES.map((choice) => (
          <Pressable
            key={choice}
            accessibilityRole="radio"
            accessibilityLabel={`Last ${choice} days`}
            accessibilityState={{ checked: days === choice }}
            aria-checked={days === choice}
            onPress={() => setDays(choice)}
            style={{
              flex: 1,
              minHeight: theme.minTapTarget,
              alignItems: "center",
              justifyContent: "center",
              borderRadius: theme.radii.full,
              borderWidth: 1,
              borderColor: theme.colors.outline,
              backgroundColor: days === choice ? theme.colors.container : "transparent",
            }}
          >
            <ThemedText variant="label" medium>{`${choice} days`}</ThemedText>
          </Pressable>
        ))}
      </View>
      {!trends && query.isPending ? <Progress label="Loading nutrition trends" /> : null}
      {query.isPlaceholderData ? <Progress label={`Loading the last ${days} days`} /> : null}
      {query.error && !authError ? (
        <LoadFailed
          what="nutrition trends"
          noun="nutrition trends"
          message={messageForLoad(query.error)}
          keptNote={trends ? "Showing the last loaded trends." : undefined}
          onRetry={() => void query.refetch()}
        />
      ) : null}
      {trends ? <TrendsBody trends={trends} /> : null}
    </TabScreen>
  );
}

function TrendsBody({ trends }: { trends: FoodTrendsResponse }) {
  const days = rangeDays(trends);
  const logged = days.filter((day) => day.summary).length;
  if (logged === 0) {
    return (
      <Card title={rangeText(trends)}>
        <ThemedText variant="title" accessibilityRole="header">
          {`No nutrition summaries in the last ${trends.days} days`}
        </ThemedText>
        <ThemedText color="muted">
          Summaries come from meals logged here or with /food, and the Google Health sync.
        </ThemedText>
      </Card>
    );
  }
  const tracks = goalTracks(days, trends.goals);
  const untracked = NUTRIENTS.filter((nutrient) => trends.goals[nutrient.key] === null);
  return (
    <>
      <ThemedText variant="overline" color="muted">
        {`${rangeText(trends)} · ${logged} of ${trends.days} days logged`}
      </ThemedText>
      {tracks.length > 0 ? (
        <DailyGoals days={days} tracks={tracks} />
      ) : (
        <Card title="No goals set">
          <ThemedText color="muted">
            Add nutrition_goals in config.yaml to see which days you hit them.
          </ThemedText>
        </Card>
      )}
      {tracks.map((track) => (
        <GoalSection key={track.nutrient.key} track={track} days={days} />
      ))}
      {tracks.length === 0
        ? NUTRIENTS.filter((n) => n.key === "calories" || n.key === "protein_g").map((nutrient) => (
            <NutrientSection key={nutrient.key} nutrient={nutrient} days={days} />
          ))
        : null}
      {untracked.length > 0 ? (
        <Section title={tracks.length > 0 ? "Without a goal" : "Daily average"}>
          <ThemedText color="muted">Over finished days with food logged.</ThemedText>
          {untracked.map((nutrient) => {
            const average = finishedAverage(days, nutrient.key);
            const value = average === null ? "—" : `${Math.round(average)} ${nutrient.unit}`;
            return (
              <View
                key={nutrient.key}
                accessible
                accessibilityLabel={`${nutrient.label}: ${value}`}
                style={{ flexDirection: "row", justifyContent: "space-between" }}
              >
                <ThemedText>{nutrient.label}</ThemedText>
                <ThemedText medium>{value}</ThemedText>
              </View>
            );
          })}
        </Section>
      ) : null}
    </>
  );
}

function streakText(streak: number): string {
  return streak >= 2 ? ` · ${streak}-day streak` : "";
}

function DailyGoals({ days, tracks }: { days: RangeDay[]; tracks: GoalTrack[] }) {
  const theme = useTheme();
  const marks = dailyMarks(days, tracks);
  const all = allGoalsSummary(marks);
  const what = tracks.length === 1 ? `${tracks[0]!.nutrient.label} goal` : "All goals";
  return (
    <Section title="Daily goals">
      <View style={{ gap: theme.spacing.xs }}>
        <ThemedText variant="headline">
          {all.judged === 0 ? "—" : `${all.met} of ${plural(all.judged, "day")}`}
        </ThemedText>
        <ThemedText color="muted">{`${what} met${streakText(all.streak)}`}</ThemedText>
      </View>
      <GoalCalendar marks={marks} />
    </Section>
  );
}

function GoalSection({ track, days }: { track: GoalTrack; days: RangeDay[] }) {
  const theme = useTheme();
  const { nutrient, goal } = track;
  const average = finishedAverage(days, nutrient.key);
  const hit =
    track.judged === 0
      ? "No finished days yet"
      : `Met ${track.met} of ${plural(track.judged, "day")}`;
  const averageText = average === null ? "" : ` · avg ${Math.round(average)} ${nutrient.unit}`;
  return (
    <Section title={nutrient.label}>
      <View style={{ gap: theme.spacing.xs }}>
        <ThemedText medium>{`${hit}${streakText(track.streak)}`}</ThemedText>
        <ThemedText color="muted">{`Goal ${ruleText(nutrient, goal)}${averageText}`}</ThemedText>
      </View>
      <GoalBarChart
        bars={chartBars(days, nutrient, goal)}
        goal={goal}
        rule={nutrient.rule}
        summary={`${nutrient.label} chart. ${hit}. Goal ${ruleText(nutrient, goal)}${averageText}.`}
      />
      <BarKey band={nutrient.rule === "target"} weekly={days.length > DAILY_BAR_LIMIT} />
    </Section>
  );
}

function NutrientSection({ nutrient, days }: { nutrient: Nutrient; days: RangeDay[] }) {
  const average = finishedAverage(days, nutrient.key);
  const averageText = average === null ? "—" : `${Math.round(average)} ${nutrient.unit}`;
  return (
    <Section title={nutrient.label} subtitle={`Average ${averageText}`}>
      <GoalBarChart
        bars={chartBars(days, nutrient, null)}
        goal={null}
        rule={nutrient.rule}
        summary={`${nutrient.label} chart, average ${averageText}.`}
      />
    </Section>
  );
}

function BarKey({ band, weekly }: { band: boolean; weekly: boolean }) {
  const parts = [
    weekly ? "Weekly averages" : "One bar per day",
    band ? "line is the goal, shaded band is ±10%" : "line is the goal",
    "green met, amber close, red off",
  ];
  return (
    <ThemedText
      variant="label"
      color="muted"
      importantForAccessibility="no"
      accessibilityElementsHidden
    >
      {parts.join(" · ")}
    </ThemedText>
  );
}
