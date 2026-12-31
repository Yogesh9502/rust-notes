export interface NoteTemplate {
  id: string;
  label: string;
  description: string;
  build: () => { title: string; body: string; tags: string[] };
}

function todayIso(): string {
  return new Date().toISOString().slice(0, 10);
}

function todayPretty(): string {
  return new Date().toLocaleDateString(undefined, {
    weekday: "short",
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

export const NOTE_TEMPLATES: NoteTemplate[] = [
  {
    id: "blank",
    label: "Blank Note",
    description: "Clean slate",
    build: () => ({
      title: "Untitled note",
      body: "",
      tags: [],
    }),
  },
  {
    id: "daily",
    label: "Daily Journal",
    description: "Goals, log & reflection",
    build: () => ({
      title: `Journal · ${todayIso()}`,
      body: `## ${todayPretty()}

### Top 3 Priorities
- [ ] 
- [ ] 
- [ ] 

### Notes & Thoughts
- 

### Gratitude / Highlight
> `,
      tags: ["journal"],
    }),
  },
  {
    id: "meeting",
    label: "Meeting Notes",
    description: "Agenda & action items",
    build: () => ({
      title: `Meeting · ${todayIso()}`,
      body: `## Details
- **Date:** ${todayPretty()}
- **Attendees:** 

### Agenda
1. 

### Key Decisions
- 

### Action Items
- [ ] `,
      tags: ["meeting"],
    }),
  },
  {
    id: "checklist",
    label: "To-Do Checklist",
    description: "Interactive task list",
    build: () => ({
      title: "Checklist",
      body: `## Focus
- [ ] 
- [ ] 

## Later
- [ ] 

## Notes
`,
      tags: ["todo"],
    }),
  },
];
