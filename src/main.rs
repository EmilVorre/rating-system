use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone)]
struct TrackRecord {
    base_elo: f64,
    results: Vec<bool>,
    peak_streak_value: f64,
    kvks_since_peak: u32,
}

#[derive(Debug, Clone, Copy)]
struct KvkOutcome {
    prep_win: bool,
    battle_win: bool,
}

#[derive(Debug, Clone)]
struct Server {
    id: u64,
    prep: TrackRecord,
    battle: TrackRecord,
    total_kvks: u32,
    kvk_outcomes: Vec<KvkOutcome>,
    rating_history: Vec<RatingSnapshot>,
}

#[derive(Debug, Clone, Serialize)]
struct RatingSnapshot {
    kvk: u32,
    final_rating: f64,
    prep_effective: f64,
    battle_effective: f64,
}

#[derive(Debug, Clone, Copy)]
enum MatchResult {
    Win,
    Loss,
    Preparation,
    Battle,
    Bye,
}

#[derive(Debug, Clone)]
struct Matchup {
    kingdom: u64,
    opponent: u64,
    result: MatchResult,
}

// ── TrackRecord ──────────────────────────────────────────────────────

impl TrackRecord {
    fn new() -> Self {
        Self {
            base_elo: 40.0,
            results: Vec::new(),
            peak_streak_value: 0.0,
            kvks_since_peak: 0,
        }
    }

    fn form(&self) -> f64 {
        if self.results.is_empty() {
            return 0.0;
        }
        let window = &self.results[self.results.len().saturating_sub(5)..];
        let wins = window.iter().filter(|&&w| w).count() as f64;
        (wins / window.len() as f64) * 10.0
    }

    fn current_streak(&self) -> u32 {
        self.results
            .iter()
            .rev()
            .take_while(|&&w| w)
            .count() as u32
    }

    fn active_streak_value_from(streak: u32) -> f64 {
        if streak == 0 {
            return 0.0;
        }
        let s = streak.min(15) as f64;
        15.0 * (s + 1.0).ln() / 16.0_f64.ln()
    }

    fn active_streak_value(&self) -> f64 {
        Self::active_streak_value_from(self.current_streak())
    }

    fn fading_memory(&self) -> f64 {
        self.peak_streak_value * (1.0 - self.kvks_since_peak as f64 / 5.0).max(0.0)
    }

    fn streak_factor(&self) -> f64 {
        self.active_streak_value().max(self.fading_memory())
    }

    fn semi_effective_rating(&self) -> f64 {
        self.base_elo + self.form() + self.streak_factor()
    }

    fn effective_rating(&self, experience: f64) -> f64 {
        self.semi_effective_rating() + experience
    }
}

// ── Server ───────────────────────────────────────────────────────────

impl Server {
    fn new(id: u64) -> Self {
        Self {
            id,
            prep: TrackRecord::new(),
            battle: TrackRecord::new(),
            total_kvks: 0,
            kvk_outcomes: Vec::new(),
            rating_history: Vec::new(),
        }
    }

    fn experience(&self) -> f64 {
        (self.total_kvks as f64 * 2.0).min(16.0)
    }

    fn effective_prep_rating(&self) -> f64 {
        self.prep.effective_rating(self.experience())
    }

    fn effective_battle_rating(&self) -> f64 {
        self.battle.effective_rating(self.experience())
    }

    fn domination_modifier(&self) -> f64 {
        let window = &self.kvk_outcomes[self.kvk_outcomes.len().saturating_sub(5)..];
        let count = window
            .iter()
            .filter(|o| o.prep_win && o.battle_win)
            .count();
        match count {
            0 => 0.0,
            1 => 0.5,
            2 => 1.5,
            3 => 3.0,
            4 => 5.5,
            _ => 8.0,
        }
    }

    fn invasion_modifier(&self) -> f64 {
        let window = &self.kvk_outcomes[self.kvk_outcomes.len().saturating_sub(5)..];
        let count = window
            .iter()
            .filter(|o| !o.prep_win && !o.battle_win)
            .count();
        match count {
            0 => 0.0,
            1 => -1.0,
            2 => -3.0,
            3 => -6.0,
            4 => -10.5,
            _ => -16.0,
        }
    }

    fn final_rating(&self) -> f64 {
        (self.effective_prep_rating() + self.effective_battle_rating()) / 2.0
            + self.domination_modifier()
            + self.invasion_modifier()
    }
}

// ── Elo math ─────────────────────────────────────────────────────────

fn effective_k(effective_track_rating: f64) -> f64 {
    let resistance = 1.0 / (1.0 + (effective_track_rating - 50.0).abs());
    16.0 * resistance
}

fn expected_score(your_base_elo: f64, opponent_semi_effective: f64) -> f64 {
    1.0 / (1.0 + 10.0_f64.powf((opponent_semi_effective - your_base_elo) / 400.0))
}

/// Compute form as if `new_result` had already been pushed onto `existing`.
fn hypothetical_form(existing: &[bool], new_result: bool) -> f64 {
    let total = existing.len() + 1;
    let start = total.saturating_sub(5);
    let mut wins: usize = 0;
    let mut count: usize = 0;
    for &r in existing.iter().skip(start) {
        if r {
            wins += 1;
        }
        count += 1;
    }
    if new_result {
        wins += 1;
    }
    count += 1;
    (wins as f64 / count as f64) * 10.0
}

/// Compute streak length as if `new_result` had been pushed.
fn hypothetical_streak(existing: &[bool], new_result: bool) -> u32 {
    if !new_result {
        return 0;
    }
    1 + existing.iter().rev().take_while(|&&w| w).count() as u32
}

/// Compute streak factor as if `new_result` had been pushed.
fn hypothetical_streak_factor(track: &TrackRecord, new_result: bool) -> f64 {
    let streak = hypothetical_streak(&track.results, new_result);
    let asv = TrackRecord::active_streak_value_from(streak);

    let (peak, kvks_since) = if asv > track.peak_streak_value {
        (asv, 0u32)
    } else {
        (track.peak_streak_value, track.kvks_since_peak + 1)
    };
    let fading = peak * (1.0 - kvks_since as f64 / 5.0).max(0.0);
    asv.max(fading)
}

/// Effective track rating after recording the result but before the Elo
/// update itself — this is used for the K-factor resistance calculation,
/// matching the spec's step ordering (record → increment → calc K).
fn hypothetical_effective_track_rating(
    track: &TrackRecord,
    new_result: bool,
    new_total_kvks: u32,
) -> f64 {
    let experience = (new_total_kvks as f64 * 2.0).min(16.0);
    let form = hypothetical_form(&track.results, new_result);
    let streak = hypothetical_streak_factor(track, new_result);
    track.base_elo + experience + form + streak
}

// ── CSV parsing ──────────────────────────────────────────────────────

fn parse_result(s: &str) -> Option<MatchResult> {
    match s.trim() {
        "Win" => Some(MatchResult::Win),
        "Loss" => Some(MatchResult::Loss),
        "Preparation" => Some(MatchResult::Preparation),
        "Battle" => Some(MatchResult::Battle),
        "Bye" => Some(MatchResult::Bye),
        _ => None,
    }
}

fn parse_csv(path: &str) -> Vec<Vec<Matchup>> {
    let num_kvks = 11;
    let mut rounds: Vec<Vec<Matchup>> = vec![Vec::new(); num_kvks];

    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_path(path)
        .expect("failed to read CSV");

    let mut rows = rdr.records();
    rows.next(); // skip row 1: KvK labels / dates
    rows.next(); // skip row 2: column headers

    for record in rows {
        let record = record.expect("failed to parse CSV record");
        let kingdom_str = record[0].trim();
        if kingdom_str.is_empty() {
            continue;
        }
        let kingdom: u64 = match kingdom_str.parse() {
            Ok(v) => v,
            Err(_) => continue,
        };

        for kvk in 0..num_kvks {
            let opp_col = 1 + kvk * 2;
            let res_col = 2 + kvk * 2;
            if res_col >= record.len() {
                break;
            }

            let opp_str = record[opp_col].trim();
            let res_str = record[res_col].trim();

            if opp_str == "N/A" {
                if res_str == "Bye" {
                    rounds[kvk].push(Matchup {
                        kingdom,
                        opponent: 0,
                        result: MatchResult::Bye,
                    });
                }
                continue;
            }

            if let (Ok(opponent), Some(result)) = (opp_str.parse::<u64>(), parse_result(res_str)) {
                rounds[kvk].push(Matchup {
                    kingdom,
                    opponent,
                    result,
                });
            }
        }
    }
    rounds
}

// ── Round processing ─────────────────────────────────────────────────

struct EloUpdate {
    id: u64,
    new_prep_elo: f64,
    new_battle_elo: f64,
    prep_win: bool,
    battle_win: bool,
}

fn process_kvk_round(servers: &mut HashMap<u64, Server>, matchups: &[Matchup]) {
    // Snapshot pre-round semi-effective ratings so all matchups in the
    // round use the same baseline regardless of processing order.
    let pre_round_semi: HashMap<u64, (f64, f64)> = servers
        .iter()
        .map(|(&id, s)| {
            (
                id,
                (
                    s.prep.semi_effective_rating(),
                    s.battle.semi_effective_rating(),
                ),
            )
        })
        .collect();

    let mut updates: Vec<EloUpdate> = Vec::new();

    for m in matchups {
        let (prep_win, battle_win) = match m.result {
            MatchResult::Win => (true, true),
            MatchResult::Loss => (false, false),
            MatchResult::Preparation => (true, false),
            MatchResult::Battle => (false, true),
            MatchResult::Bye => continue,
        };

        servers
            .entry(m.kingdom)
            .or_insert_with(|| Server::new(m.kingdom));
        servers
            .entry(m.opponent)
            .or_insert_with(|| Server::new(m.opponent));

        let server = &servers[&m.kingdom];
        let new_total = server.total_kvks + 1;

        // Opponent's pre-round semi-effective (defaults for unknowns)
        let (opp_prep_semi, opp_battle_semi) =
            pre_round_semi.get(&m.opponent).copied().unwrap_or((40.0, 40.0));

        // K-factor uses the hypothetical effective rating (post-record,
        // pre-elo-update), matching spec steps 1-3.
        let prep_eff =
            hypothetical_effective_track_rating(&server.prep, prep_win, new_total);
        let battle_eff =
            hypothetical_effective_track_rating(&server.battle, battle_win, new_total);

        let k_prep = effective_k(prep_eff);
        let k_battle = effective_k(battle_eff);

        let prep_expected = expected_score(server.prep.base_elo, opp_prep_semi);
        let battle_expected = expected_score(server.battle.base_elo, opp_battle_semi);

        let prep_actual = if prep_win { 1.0 } else { 0.0 };
        let battle_actual = if battle_win { 1.0 } else { 0.0 };

        updates.push(EloUpdate {
            id: m.kingdom,
            new_prep_elo: server.prep.base_elo + k_prep * (prep_actual - prep_expected),
            new_battle_elo: server.battle.base_elo
                + k_battle * (battle_actual - battle_expected),
            prep_win,
            battle_win,
        });
    }

    for u in updates {
        let server = servers.get_mut(&u.id).unwrap();

        server.prep.results.push(u.prep_win);
        server.battle.results.push(u.battle_win);
        server
            .kvk_outcomes
            .push(KvkOutcome {
                prep_win: u.prep_win,
                battle_win: u.battle_win,
            });
        server.total_kvks += 1;

        server.prep.base_elo = u.new_prep_elo;
        server.battle.base_elo = u.new_battle_elo;

        // Update peak streak / fading-memory bookkeeping for each track.
        for track in [&mut server.prep, &mut server.battle] {
            let asv = track.active_streak_value();
            if asv > track.peak_streak_value {
                track.peak_streak_value = asv;
                track.kvks_since_peak = 0;
            } else {
                track.kvks_since_peak += 1;
            }
        }
    }
}

fn snapshot_ratings(servers: &mut HashMap<u64, Server>, kvk_number: u32) {
    for server in servers.values_mut() {
        if server.total_kvks == 0 {
            continue;
        }
        let already = server.rating_history.last().map(|s| s.kvk);
        if already == Some(kvk_number) {
            continue;
        }
        server.rating_history.push(RatingSnapshot {
            kvk: kvk_number,
            final_rating: round1(server.final_rating()),
            prep_effective: round1(server.effective_prep_rating()),
            battle_effective: round1(server.effective_battle_rating()),
        });
    }
}

// ── Display helpers ──────────────────────────────────────────────────

fn print_leaderboard(servers: &HashMap<u64, Server>, limit: Option<usize>) {
    let mut rated: Vec<&Server> = servers.values().filter(|s| s.total_kvks > 0).collect();
    rated.sort_by(|a, b| {
        b.final_rating()
            .partial_cmp(&a.final_rating())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let show = limit.unwrap_or(rated.len());
    println!(
        "{:>4}  {:>7}  {:>7}  {:>7}  {:>7}  {:>7}  {:>7}  {:>7}  {:>5}  {:>5}  {:>4}",
        "Rank", "Kingdom", "Final", "Prep", "PBase", "Battle", "BBase", "Exp", "Form", "Strk", "KvKs"
    );
    println!("{}", "-".repeat(88));

    for (rank, s) in rated.iter().take(show).enumerate() {
        println!(
            "{:>4}  {:>7}  {:>7.1}  {:>7.1}  {:>7.1}  {:>7.1}  {:>7.1}  {:>7.1}  {:>5.1}/{:<5.1}  {:>5.1}/{:<5.1}  {:>4}",
            rank + 1,
            s.id,
            s.final_rating(),
            s.effective_prep_rating(),
            s.prep.base_elo,
            s.effective_battle_rating(),
            s.battle.base_elo,
            s.experience(),
            s.prep.form(),
            s.battle.form(),
            s.prep.streak_factor(),
            s.battle.streak_factor(),
            s.total_kvks,
        );
    }
}

// ── JSON export ──────────────────────────────────────────────────────

#[derive(Serialize)]
struct TrackOutput {
    base_elo: f64,
    form: f64,
    streak_factor: f64,
    effective_rating: f64,
    current_streak: u32,
    results: Vec<String>,
}

#[derive(Serialize)]
struct KingdomOutput {
    kingdom: u64,
    rank: u32,
    final_rating: f64,
    prep: TrackOutput,
    battle: TrackOutput,
    experience: f64,
    total_kvks: u32,
    domination_modifier: f64,
    invasion_modifier: f64,
    dominations_last_5: u32,
    invasions_last_5: u32,
    match_history: Vec<String>,
    rating_history: Vec<RatingSnapshot>,
}

#[derive(Serialize)]
struct RatingsOutput {
    generated_at: String,
    total_kvk_rounds: usize,
    total_kingdoms: usize,
    rankings: Vec<KingdomOutput>,
}

fn result_label(outcome: &KvkOutcome) -> String {
    match (outcome.prep_win, outcome.battle_win) {
        (true, true) => "Win".into(),
        (false, false) => "Loss".into(),
        (true, false) => "Preparation".into(),
        (false, true) => "Battle".into(),
    }
}

fn build_track_output(track: &TrackRecord, experience: f64) -> TrackOutput {
    TrackOutput {
        base_elo: round1(track.base_elo),
        form: round1(track.form()),
        streak_factor: round1(track.streak_factor()),
        effective_rating: round1(track.effective_rating(experience)),
        current_streak: track.current_streak(),
        results: track.results.iter().map(|&w| if w { "W" } else { "L" }.into()).collect(),
    }
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn dom_count(outcomes: &[KvkOutcome]) -> u32 {
    let w = &outcomes[outcomes.len().saturating_sub(5)..];
    w.iter().filter(|o| o.prep_win && o.battle_win).count() as u32
}

fn inv_count(outcomes: &[KvkOutcome]) -> u32 {
    let w = &outcomes[outcomes.len().saturating_sub(5)..];
    w.iter().filter(|o| !o.prep_win && !o.battle_win).count() as u32
}

fn export_json(servers: &HashMap<u64, Server>, num_rounds: usize) {
    let mut rated: Vec<&Server> = servers.values().filter(|s| s.total_kvks > 0).collect();
    rated.sort_by(|a, b| {
        b.final_rating()
            .partial_cmp(&a.final_rating())
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let rankings: Vec<KingdomOutput> = rated
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let exp = s.experience();
            KingdomOutput {
                kingdom: s.id,
                rank: (i + 1) as u32,
                final_rating: round1(s.final_rating()),
                prep: build_track_output(&s.prep, exp),
                battle: build_track_output(&s.battle, exp),
                experience: round1(exp),
                total_kvks: s.total_kvks,
                domination_modifier: round1(s.domination_modifier()),
                invasion_modifier: round1(s.invasion_modifier()),
                dominations_last_5: dom_count(&s.kvk_outcomes),
                invasions_last_5: inv_count(&s.kvk_outcomes),
                match_history: s.kvk_outcomes.iter().map(result_label).collect(),
                rating_history: s.rating_history.clone(),
            }
        })
        .collect();

    let output = RatingsOutput {
        generated_at: chrono_free_timestamp(),
        total_kvk_rounds: num_rounds,
        total_kingdoms: rankings.len(),
        rankings,
    };

    let json = serde_json::to_string_pretty(&output).expect("failed to serialize JSON");
    std::fs::write("data/ratings.json", &json).expect("failed to write ratings.json");
    println!("Wrote data/ratings.json ({} bytes, {} kingdoms)", json.len(), output.total_kingdoms);
}

fn chrono_free_timestamp() -> String {
    let output = std::process::Command::new("date")
        .arg("--iso-8601=seconds")
        .output();
    match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(_) => "unknown".into(),
    }
}

// ── Main ─────────────────────────────────────────────────────────────

fn main() {
    let rounds = parse_csv("data/Kingshot KvK Results - Results.csv");
    let mut servers: HashMap<u64, Server> = HashMap::new();

    for (i, round) in rounds.iter().enumerate() {
        process_kvk_round(&mut servers, round);
        snapshot_ratings(&mut servers, (i + 1) as u32);
        println!("\n=== After KvK {} ({} matchups) ===\n", i + 1, round.len());
        print_leaderboard(&servers, Some(10));
    }

    let tracked: Vec<&Server> = servers
        .values()
        .filter(|s| s.total_kvks > 0)
        .collect();

    println!("\n{}", "=".repeat(88));
    println!(
        "  FINAL RATINGS — {} kingdoms rated after {} KvK rounds",
        tracked.len(),
        rounds.len()
    );
    println!("{}\n", "=".repeat(88));
    print_leaderboard(&servers, Some(20));

    export_json(&servers, rounds.len());
}
