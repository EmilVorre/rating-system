# KvK Rating System — Technical Specification
*Rust Implementation Reference*

---

## 1. Overview

This document specifies a dual-track Elo-based rating system for Kingdom vs Kingdom (KvK) matchups. KvKs occur every 4 weeks. Each matchup consists of two independent phases: **Prep** and **Battle**. These are tracked and rated separately, then combined into a Final Rating.

All servers start at a base rating of **24**. The system is designed to center around **50** as the true average, which a server reaches only after earning experience through active participation.

---

## 2. Rating Architecture

### 2.1 Dual Track System

Every server maintains two completely independent Elo tracks:
- **Prep Track** — rating for the preparation phase of each KvK
- **Battle Track** — rating for the battle phase of each KvK

These two tracks never influence each other's calculations. A server can be a prep specialist with a high Prep Track and a low Battle Track, or vice versa.

### 2.2 Track Components

Each track's Effective Rating is composed of four components:

| Component | Type | Range | Description |
|---|---|---|---|
| Base Elo | Mutable | Starts at 40 | The core rating value. The only value that changes via Elo calculation after each KvK. |
| Experience | Persistent modifier | 0 to +16 | Recalculated from KvK count. Never permanently added to Base Elo. |
| Form | Persistent modifier | 0 to +10 | Recalculated from last 5 KvKs on this track. Never permanently added. |
| Streak Factor | Persistent modifier | 0 to +15 | Recalculated from streak history with fading memory. Never permanently added. |

> **CRITICAL:** Experience, Form, and Streak Factor are persistent modifiers that sit alongside Base Elo. They are recalculated after each KvK from historical data but are **never permanently added to Base Elo**. Base Elo is the only value modified by the Elo calculation itself. If Form drops, the displayed rating drops without touching Base Elo. When Form recovers, the rating naturally rises again.

### 2.3 Effective Track Rating Formula

```
Effective Track Rating = Base Elo + Experience + Form + Streak Factor
```

### 2.4 Final Rating Formula

```
Final Rating = (Effective Prep Rating + Effective Battle Rating) / 2
             + Domination Modifier    (0 to +8)
             + Invasion Modifier      (0 to -16)
```

---

## 3. Starting Values

| Parameter | Value | Notes |
|---|---|---|
| Starting Rating (displayed) | 24 | All new servers begin here |
| Base Elo (per track) | 40 | Gravity center of the system is 50 |
| Experience at start | 0 | Grows to 16 over first 8 KvKs |
| Form at start | 0 | No history yet |
| Streak Factor at start | 0 | No history yet |

A brand new server displays a rating of **24** (40 Base Elo − 16 missing Experience). After 8 KvKs of average play, a server will naturally reach **50**, the true average baseline.

---

## 4. Base Elo Movement

### 4.1 Standard Elo Calculation

After each KvK, Base Elo on each track is updated using the standard Elo formula, using the opponent's track-specific rating:

```
Expected Score = 1 / (1 + 10 ^ ((Opponent Track Elo - Your Track Elo) / 400))
New Base Elo   = Old Base Elo + Effective K * (Actual - Expected)
```

Where:
- `Actual = 1.0` for a win on that track
- `Actual = 0.0` for a loss on that track

### 4.2 Opponent Rating Used Per Track

Each track uses the opponent's rating for **that track only**:
- Prep Elo calculation uses opponent's **Prep Semi Effective Rating**
- Battle Elo calculation uses opponent's **Battle Semi Effective Rating**

The **Semi Effective Track Rating** is the opponent's full Effective Track Rating minus Experience:

```
Semi Effective Track Rating = Base Elo + Form + Streak Factor
```

Experience is excluded because it reflects how long a server has been in the system, which should not inflate the points up for grabs in a matchup. Form and Streak Factor are included because they are live performance indicators that reflect how dangerous the opponent currently is.

So the full Expected Score formula is:

```
Expected Score = 1 / (1 + 10 ^ ((Opponent Semi Effective Track Rating - Your Base Elo) / 400))
```

Beating a server that is on a long win streak with great form rewards you significantly more than beating a server with the same Base Elo but poor recent performance.

### 4.3 Effective K Factor

The base K factor is **16**, dampened by a resistance factor that creates gravitational pull toward 50:

```
Resistance Factor = 1.0 / (1.0 + abs(Current Rating - 50.0))
Effective K       = 16.0 * Resistance Factor
```

| Rating | Distance from 50 | Resistance Factor | Effective K |
|---|---|---|---|
| 30 | 20 | 0.048 | 0.8 |
| 40 | 10 | 0.091 | 1.5 |
| 50 | 0 | 1.000 | 16.0 |
| 55 | 5 | 0.167 | 2.7 |
| 60 | 10 | 0.091 | 1.5 |
| 70 | 20 | 0.048 | 0.8 |
| 30 | 20 | 0.048 | 0.8 |

Ratings are most volatile near 50 and increasingly stable the further a server drifts from center. Elite ratings above 70 are genuinely hard to reach and hard to lose.

---

## 5. Experience Factor

Experience rewards servers that have enough match history to be reliably rated. It grows linearly and caps permanently at 8 KvKs.

```
Experience = min(kvks_played * 2, 16)
```

| KvKs Played | Experience Value | Real Time (~4wk cycle) |
|---|---|---|
| 0 | 0 | New server enter KvK pool |
| 1 | 2 | ~1 month |
| 2 | 4 | ~2 months |
| 3 | 6 | ~3 months |
| 4 | 8 | ~4 months |
| 5 | 10 | ~5 months |
| 6 | 12 | ~6 months |
| 7 | 14 | ~7 months |
| 8+ | 16 (cap) | ~8 months+ |

Experience is shared across both tracks. It represents overall match history, not track-specific performance.

---

## 6. Form Modifier

Form reflects recent performance on each track independently, based on the last 5 KvKs for that track.

```
Form = (wins_in_last_5 / 5.0) * 10.0
```

| Wins in Last 5 | Form Value |
|---|---|
| 5 / 5 | 10.0 (peak form) |
| 4 / 5 | 8.0 |
| 3 / 5 | 6.0 (average) |
| 2 / 5 | 4.0 |
| 1 / 5 | 2.0 |
| 0 / 5 | 0.0 (poor form) |

Form is recalculated fresh after every KvK. It only looks at the track it belongs to, so a server can have high prep form and low battle form simultaneously. If fewer than 5 KvKs have been played, scale proportionally using available results.

---

## 7. Streak Factor

### 7.1 Active Streak Value

The streak factor rewards consistency on a single track. It grows logarithmically from streak 1 to streak 15, where it reaches the hard cap of 15.

```
Active Streak Value = 15.0 * ln(streak + 1) / ln(16)
```

| Win Streak | Streak Value | Real Time |
|---|---|---|
| 1 | ~2.0 | ~1 month |
| 2 | ~4.0 | ~2 months |
| 3 | ~5.7 | ~3 months |
| 5 | ~8.6 | ~5 months |
| 7 | ~10.6 | ~7 months |
| 10 | ~13.0 | ~10 months |
| 12 | ~13.9 | ~12 months |
| 15 | 15.0 (cap) | ~15 months |

### 7.2 Fading Memory

The streak factor maintains a fading memory of the peak value it ever reached. This memory decays linearly over 5 KvKs, **regardless of whether those KvKs are wins or losses**. A server coming off a great streak does not immediately lose all streak value.

```
Fading Memory = peak_streak_value * max(0.0, 1.0 - kvks_since_peak / 5.0)
```

### 7.3 Final Streak Factor

At any moment, the Streak Factor is the higher of the active streak value and the fading memory:

```
Streak Factor = max(Active Streak Value, Fading Memory)
```

If a new active streak rises above the current fading memory at any point, it becomes the new active value. If it surpasses the old peak, it sets a new peak and resets `kvks_since_peak` to 0.

### 7.4 Example

| KvK | Result | Active Streak | Fading Memory | Streak Factor |
|---|---|---|---|---|
| 10 | Win | 13.0 (new peak) | 13.0 | 13.0 |
| 11 | Loss | 0 | 10.4 (13 × 4/5) | 10.4 |
| 12 | Loss | 0 | 7.8 (13 × 3/5) | 7.8 |
| 13 | Win | 2.0 | 5.2 (13 × 2/5) | 5.2 |
| 14 | Win | 4.0 | 2.6 (13 × 1/5) | 4.0 |
| 15 | Win | 5.7 | 0.0 (expired) | 5.7 |

---

## 8. Domination & Invasion Modifier

### 8.1 Definitions

| Outcome | Prep | Battle | Classification |
|---|---|---|---|
| Domination | Win | Win | Full sweep win (2-0) |
| Split | Win | Loss | One track each |
| Split | Loss | Win | One track each |
| Invasion | Loss | Loss | Full sweep loss (0-2) |

### 8.2 How It Is Applied

The Domination and Invasion modifiers are applied to the **Final Rating only**. They do not affect individual track ratings. They are calculated from the last 5 KvKs and tracked completely independently of each other — both can apply simultaneously.

### 8.3 Domination Modifier (0 to +8)

Exponential scaling. Each successive domination in the last 5 KvKs is worth more than the last:

| Dominations in Last 5 | Modifier |
|---|---|
| 0 | +0.0 |
| 1 | +0.5 |
| 2 | +1.5 |
| 3 | +3.0 |
| 4 | +5.5 |
| 5 | +8.0 |

### 8.4 Invasion Modifier (0 to -16)

Exponential scaling, asymmetric to domination. Invasions are punished approximately twice as hard as dominations are rewarded:

| Invasions in Last 5 | Modifier |
|---|---|
| 0 | 0.0 |
| 1 | -1.0 |
| 2 | -3.0 |
| 3 | -6.0 |
| 4 | -10.5 |
| 5 | -16.0 |

---

## 9. Data Structures

```rust
struct TrackRecord {
    base_elo: f64,                // Starts at 40.0
    kvk_results: Vec<bool>,       // true = win, ordered oldest to newest
    peak_streak_value: f64,       // Highest streak value ever reached on this track
    kvks_since_peak: u32,         // KvKs played since peak was set
}

struct Server {
    id: u64,
    name: String,
    prep: TrackRecord,
    battle: TrackRecord,
    event_history: Vec<KvkEvent>, // Full chronological history including gaps
    total_kvks: u32,              // For experience calculation
}

struct KvkResult {
    opponent_id: u64,
    prep_win: bool,
    battle_win: bool,
    timestamp: u64,               // Unix timestamp
}

enum KvkEvent {
    Match(KvkResult),
    Gap {
        start_timestamp: u64,     // When the gap began (end of last KvK)
        end_timestamp: u64,       // When they returned (start of next KvK)
        kvk_cycles_missed: u32,   // How many KvK cycles were skipped
    },
}
```

Gaps are logged as first class events in `event_history` rather than simply an absence of data. This means the full chronological timeline of a server is always preserved — when they were active, how long they went dark, and how their rating looked at any point in history can all be reconstructed and displayed. The `kvk_cycles_missed` field allows the display layer to show exactly how many KvK cycles a server sat out.

---

## 10. Calculation Order Per KvK

When a KvK result is logged, execute in this exact order:

1. Record the raw result (`prep_win`, `battle_win`) in `kvk_history` and both `TrackRecord.kvk_results`.
2. Increment `total_kvks`.
3. Calculate `Effective K` for each track using current displayed rating and resistance factor.
4. Calculate `Expected Score` for each track using opponent's Effective Track Rating.
5. Update `Base Elo` on each track independently using the Elo formula.
6. Recalculate `Experience` from `total_kvks` (capped at 16).
7. Recalculate `Form` for each track from last 5 results on that track.
8. Recalculate `Active Streak Value` for each track from current consecutive win streak.
9. Update fading memory on each track:
   - If new `Active Streak Value` exceeds `peak_streak_value`, set new peak and reset `kvks_since_peak` to 0.
   - Otherwise increment `kvks_since_peak`.
10. Set `Streak Factor = max(Active Streak Value, Fading Memory)` for each track.
11. Calculate `Effective Track Ratings` for both tracks.
12. Count dominations and invasions in last 5 KvKs from `kvk_history`.
13. Apply Domination and Invasion modifiers to produce `Final Rating`.

---

## 11. Rating Ranges Summary

| Server State | Expected Rating |
|---|---|
| Brand new server, no history | 24 |
| Active server, 8 KvKs, average performance | ~50 |
| Strong server, good form and streak | 60–70 |
| Elite server, peak everything firing | ~81 per track |
| Server suffering heavy invasion streak | Can drop significantly below 24 |

---

## 12. Implementation Notes

**KvK Cadence:** All history windows (last 5 KvKs, fading memory over 5 KvKs) represent approximately 4–5 months of real time given the 4-week KvK cycle.

**Floating Point:** Use `f64` throughout. All modifier values and Elo calculations should remain as floats until final display, where they can be rounded to 1 decimal place.

**New Server Matchups:** When a server with fewer than 5 KvKs is involved, use only available results for Form (scale proportionally) and use 0 for Streak Factor.

**Persistence:** `base_elo`, `kvk_history`, `total_kvks`, `peak_streak_value`, and `kvks_since_peak` must all be persisted to storage. `Experience`, `Form`, and `Streak Factor` are derived values and can be recalculated on load.

**Inactivity & Gaps:** If a server does not participate in a KvK cycle, their rating state is completely frozen. Fading Memory does not decay, win streaks are preserved, Form is unchanged, and Experience does not increment. This is handled automatically by the data structure — since `kvks_since_peak` is a counter of KvKs played rather than real time elapsed, it simply does not increment during inactivity. No special gap-handling logic is required. A server returning after any period of inactivity resumes from exactly the rating state they left.
