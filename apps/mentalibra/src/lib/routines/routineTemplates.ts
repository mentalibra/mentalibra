/** What a new routine can begin with. Templates only fill in the form. */
import { t, type Locale, type MessageKey } from "../i18n.ts";
import type { PersonName } from "../tasks/tasks.ts";
import type { RoutineInput } from "./routines.ts";

type TemplateStep = {
  title: MessageKey;
  minutes: number;
  isBreak?: boolean;
};

export type RoutineTemplate = {
  title: MessageKey;
  goalTime: string;
  weekdays: number[];
  steps: TemplateStep[];
};

const everyDay = [1, 2, 3, 4, 5, 6, 7];
const schoolDays = [1, 2, 3, 4, 5];

/** For whoever wants to begin with nothing. */
export const emptyTemplate: RoutineTemplate = {
  title: "routineEmpty",
  goalTime: "20:00",
  weekdays: everyDay,
  steps: [],
};

export const routineTemplates: RoutineTemplate[] = [
  {
    title: "routineEvening",
    goalTime: "20:00",
    weekdays: everyDay,
    steps: [
      { title: "stepCook", minutes: 30 },
      { title: "stepEat", minutes: 40 },
      { title: "stepParentsBreak", minutes: 30, isBreak: true },
      { title: "stepTeeth", minutes: 30 },
      { title: "stepRead", minutes: 30 },
    ],
  },
  {
    title: "routineMorning",
    goalTime: "07:45",
    weekdays: schoolDays,
    steps: [
      { title: "stepWake", minutes: 15 },
      { title: "stepBreakfast", minutes: 25 },
      { title: "stepTeethMorning", minutes: 20 },
      { title: "stepShoes", minutes: 10 },
    ],
  },
  {
    title: "routinePickUp",
    goalTime: "15:00",
    weekdays: schoolDays,
    steps: [
      { title: "stepPackSnack", minutes: 10 },
      { title: "stepWay", minutes: 20 },
    ],
  },
  {
    title: "routineHomework",
    goalTime: "16:30",
    weekdays: schoolDays,
    steps: [
      { title: "stepSnack", minutes: 20, isBreak: true },
      { title: "stepHomework", minutes: 40 },
      { title: "stepPackBag", minutes: 10 },
    ],
  },
];

/** What the form begins with. Whoever creates a routine carries it out. */
export const newRoutine = (
  locale: Locale,
  template: RoutineTemplate,
  persons: PersonName[],
): RoutineInput => ({
  title: template === emptyTemplate ? "" : t(locale, template.title),
  goal_time: template.goalTime,
  time_zone: null,
  weekdays: [...template.weekdays],
  steps: template.steps.map(({ title, minutes, isBreak = false }) => ({
    step_id: null,
    title: t(locale, title),
    minutes,
    is_break: isBreak,
  })),
  member_ids: persons.filter(({ is_me }) => is_me).map((me) => me.person_id),
  person_ids: [],
  lead_minutes: 15,
  holds_back: true,
  paused_until: null,
});
