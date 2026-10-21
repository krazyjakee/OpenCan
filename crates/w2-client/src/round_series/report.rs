//!Accessible observation cells from the accepted terminal accounting rows.
//!These are descriptive fallbacks for verified4157d0 counters, not original
//!Score/Kills columns, a new accumulator, or the series winner predicate.
use w2_app::{
    TeamId,
    round_series::{WormDamageCounts, WormRoundDamage},
};
use w2_ui as ui;

#[derive(Clone, Copy, Debug, Hash)]
pub(super) enum Scope {
    Accumulated,
    Round(usize),
}

impl Scope {
    fn label(self) -> String {
        match self {
            Self::Accumulated => "Accumulated rounds".to_owned(),
            Self::Round(round) => format!("Round {round}"),
        }
    }
}

fn values(counts: WormDamageCounts) -> [(&'static str, i32); 5] {
    [
        ("Health removed from other teams", counts.other_team_removed),
        (
            "Health removed from the same team",
            counts.same_team_removed,
        ),
        ("Health removed from this worm", counts.received),
        (
            "Other-team zero-health outcomes",
            counts.other_team_zero_health,
        ),
        (
            "Same-team zero-health outcomes",
            counts.same_team_zero_health,
        ),
    ]
}

pub(super) fn draw(
    ui: &mut ui::Ui,
    scope: Scope,
    rows: &[WormRoundDamage],
    names: &[(TeamId, &str)],
) {
    ui.push_id(("round67-observed-statistics", scope), |ui| {
        for row in rows {
            //Names are presentation only. Physical application identity and
            //worm number keep even equal display names as distinct reports.
            let name = names.iter().find(|(id,_)| *id == row.team)
                .map(|(_,name)| name.chars().take(super::MAX_RESULT_NAME_CHARS).collect::<String>())
                .unwrap_or_else(|| format!("Team {}", row.team.0));
            ui.push_id((row.team.0,row.worm), |ui| {
                ui.label(format!("{name} · Worm {}", row.worm));
                ui::Grid::new("observed-values").show(ui, |ui| {
                    for (label,value) in values(row.counts) {
                        ui.label(label);
                        let response = ui.label(value.to_string());
                        let accessible = format!("{}: {name}; worm {}: {label}", scope.label(), row.worm);
                        ui.ctx().accesskit_node_builder(response.id, |node| {
                            node.set_label(accessible);
                            node.set_value(value.to_string());
                            node.set_description("Accepted committed health accounting. Signed wrapping source counter; not an inferred score or a cause of death.");
                        });
                        ui.end_row();
                    }
                });
            });
        }
    });
}
