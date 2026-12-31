# Brand — UniBridge

_Status: provisional_

Chosen during the first build so the prototype has a consistent look. Run `/brand-design` to replace it with a palette you pick yourself.

## Direction

Calm and trustworthy, warm rather than corporate. The audience is a nervous new arrival, often reading in their second language.

UniBridge is an independent student-led pilot. It deliberately does **not** use Durham University's palatinate purple, crest or name styling, so it is never mistaken for an official university service.

## Colour

Defined as CSS variables in `style/main.css`, with a dark set that follows the device setting.

| Token | Light | Use |
|-------|-------|-----|
| `--background` | `oklch(0.985 0.006 90)` | Warm paper page background |
| `--foreground` | `oklch(0.24 0.03 250)` | Ink text |
| `--primary` | `oklch(0.44 0.08 195)` | Deep teal: main buttons, selected state, icons |
| `--accent` | `oklch(0.95 0.03 190)` | Pale teal: active navigation, information panels |
| `--highlight` | `oklch(0.88 0.12 88)` | Amber: "Free", ratings, waiting states. Use sparingly |
| `--success` | `oklch(0.47 0.11 155)` | Verified, completed, paid |
| `--destructive` | `oklch(0.53 0.2 27)` | Cancel, reject, urgent warnings |
| `--muted-foreground` | `oklch(0.47 0.02 250)` | Secondary text |

Always use the tokens (`bg-primary`, `text-muted-foreground`), never raw colour values.

The welcome page adds a morning-light background and a 3D scene (`src/bridge/`): a violet V and K (`--scene-letter`) joined by an amber bridge (`--scene-bridge`). The violet is brighter and bluer than palatinate on purpose. Keep both colours to that scene.

## Typography

- **Headings:** Bricolage Grotesque.
- **Body and numbers:** Geist. Money and times use tabular figures.
- **Chinese:** the device's own font (PingFang SC, Microsoft YaHei, Noto Sans SC). No Chinese web font is downloaded.

## Voice

- Short, plain sentences. Say what to do next.
- Never blame the student. Scams are run by professionals.
- Name the safe behaviour positively ("You keep your documents in your own hands").
- Sentence case everywhere. No exclamation marks in safety content.
- Chinese copy is written directly, not translated word for word. Providers are called 向导.
