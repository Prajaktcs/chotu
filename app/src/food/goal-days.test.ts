import type { FoodTrendsResponse } from "@/api";

import {
  allGoalsSummary,
  chartBars,
  dailyMarks,
  finishedAverage,
  goalStatus,
  goalTracks,
  NUTRIENTS,
  rangeDays,
} from "./goal-days";

const day = (date: string, calories: number, protein_g: number) => ({
  date,
  calories,
  protein_g,
  carbs_g: 100,
  fat_g: 50,
  fiber_g: 0,
});

const goals: FoodTrendsResponse["goals"] = {
  calories: 2000,
  protein_g: 150,
  carbs_g: null,
  fat_g: null,
  fiber_g: null,
};

describe("goalStatus", () => {
  it("judges floor goals as reach-or-more", () => {
    expect(goalStatus("floor", 150, 150)).toBe("met");
    expect(goalStatus("floor", 200, 150)).toBe("met");
    expect(goalStatus("floor", 135, 150)).toBe("close");
    expect(goalStatus("floor", 134, 150)).toBe("off");
  });

  it("judges target goals within 10% either way", () => {
    expect(goalStatus("target", 2200, 2000)).toBe("met");
    expect(goalStatus("target", 1800, 2000)).toBe("met");
    expect(goalStatus("target", 2300, 2000)).toBe("close");
    expect(goalStatus("target", 2500, 2000)).toBe("off");
    expect(goalStatus("target", 1500, 2000)).toBe("off");
  });
});

describe("goal tracking over a range", () => {
  const trends = {
    from: "2026-11-01",
    to: "2026-11-05",
    summaries: [
      day("2026-11-01", 2000, 160),
      day("2026-11-02", 2050, 155),
      // Nov 3 has no summary; Nov 4 is a steps-only sync row with no food.
      { ...day("2026-11-04", 0, 0), carbs_g: 0, fat_g: 0 },
      day("2026-11-05", 900, 60),
    ],
  };
  const days = rangeDays(trends);
  const tracks = goalTracks(days, goals);

  it("lists every day and treats food-less rows as not logged", () => {
    expect(days.map((d) => d.date)).toEqual([
      "2026-11-01",
      "2026-11-02",
      "2026-11-03",
      "2026-11-04",
      "2026-11-05",
    ]);
    expect(days.map((d) => d.summary !== null)).toEqual([true, true, false, false, true]);
    expect(days[4]!.isToday).toBe(true);
  });

  it("does not count today against a goal until it is met", () => {
    const protein = tracks.find((t) => t.nutrient.key === "protein_g")!;
    expect(protein.days.map((d) => d.mark)).toEqual(["met", "met", null, null, "pending"]);
    expect(protein).toMatchObject({ met: 2, judged: 2 });
  });

  it("ends a streak at an unlogged day", () => {
    const protein = tracks.find((t) => t.nutrient.key === "protein_g")!;
    expect(protein.streak).toBe(0);
    const unbroken = goalTracks(rangeDays({ ...trends, to: "2026-11-02" }), goals);
    expect(unbroken.map((t) => t.streak)).toEqual([2, 2]);
  });

  it("marks each day by how many goals it met", () => {
    expect(dailyMarks(days, tracks).map((m) => m.state)).toEqual([
      "all",
      "all",
      "empty",
      "empty",
      "pending",
    ]);
    expect(allGoalsSummary(dailyMarks(days, tracks))).toEqual({ met: 2, judged: 2, streak: 0 });
  });

  it("averages finished days only", () => {
    expect(finishedAverage(days, "calories")).toBe(2025);
  });
});

describe("chartBars", () => {
  const calories = NUTRIENTS[0]!;

  it("charts weekly averages past 28 days, latest week last", () => {
    const summaries = Array.from({ length: 30 }, (_, i) => {
      const date = `2026-10-${String(i + 1).padStart(2, "0")}`;
      return day(date, i < 9 ? 3000 : 2000, 150);
    });
    const bars = chartBars(
      rangeDays({ from: "2026-10-01", to: "2026-10-30", summaries }),
      calories,
      2000,
    );
    expect(bars.map((b) => b.span)).toEqual([2, 7, 7, 7, 7]);
    expect(bars[0]).toMatchObject({ date: "2026-10-01", value: 3000, mark: "off" });
    expect(bars[4]).toMatchObject({ date: "2026-10-24", value: 2000, mark: "met" });
  });
});
