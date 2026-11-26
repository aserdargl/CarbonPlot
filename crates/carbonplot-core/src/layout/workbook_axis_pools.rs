use std::collections::BTreeMap;

type AxisRange = [f64; 2];

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WorkbookAxisPools {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    x: BTreeMap<String, WorkbookAxisPool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    y: BTreeMap<String, WorkbookAxisPool>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WorkbookAxisPool {
    members: Vec<String>,
    bounds: Option<AxisRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    basis: Option<WorkbookAxisBasis>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct WorkbookAxisBasis {
    logarithmic: bool,
    unit: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum WorkbookAxis {
    X,
    Y,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum WorkbookAxisAction {
    Assign {
        axis: WorkbookAxis,
        pool: Option<String>,
        panels: Vec<String>,
    },
    Bounds {
        panel: String,
        axis: WorkbookAxis,
        bounds: Option<AxisRange>,
        basis: Option<WorkbookAxisBasis>,
    },
    Resolve {
        panels: BTreeMap<String, [Option<WorkbookAxisDomain>; 2]>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkbookAxisDomain {
    bounds: AxisRange,
    logarithmic: bool,
    unit: String,
}

fn valid_axis_range([low, high]: AxisRange) -> bool {
    low.is_finite() && high.is_finite() && high > low && (high - low).is_finite()
}

impl WorkbookAxisPools {
    fn is_empty(&self) -> bool {
        self.x.is_empty() && self.y.is_empty()
    }

    fn detach(&mut self, panel: &str) {
        for pools in [&mut self.x, &mut self.y] {
            pools.retain(|_, pool| {
                pool.members.retain(|member| member != panel);
                !pool.members.is_empty()
            });
        }
    }

    fn validate(&self, panels: &[Panel]) -> Result<()> {
        for pools in [&self.x, &self.y] {
            let mut seen = HashSet::new();
            for (name, pool) in pools {
                if name.trim().is_empty()
                    || name.chars().count() > 48
                    || pool.members.is_empty()
                    || pool.bounds.is_some_and(|bounds| !valid_axis_range(bounds))
                    || pool
                        .members
                        .iter()
                        .any(|id| !panels.iter().any(|panel| &panel.id == id) || !seen.insert(id))
                {
                    return Err("Invalid workbook axis pool.".into());
                }
            }
        }
        Ok(())
    }

    fn apply(&mut self, action: WorkbookAxisAction, panels: &[Panel]) -> Result<()> {
        match action {
            WorkbookAxisAction::Assign {
                axis,
                pool,
                panels: members,
            } => {
                if members.is_empty()
                    || members
                        .iter()
                        .any(|id| !panels.iter().any(|panel| &panel.id == id))
                {
                    return Err("Unknown workbook plot.".into());
                }
                let pools = match axis {
                    WorkbookAxis::X => &mut self.x,
                    WorkbookAxis::Y => &mut self.y,
                };
                let previous = pool.as_ref().and_then(|name| pools.get(name));
                let bounds = previous.and_then(|pool| pool.bounds);
                let basis = previous.and_then(|pool| pool.basis.clone());
                pools.retain(|_, existing| {
                    existing.members.retain(|id| !members.contains(id));
                    !existing.members.is_empty()
                });
                if let Some(name) = pool {
                    let target = pools.entry(name).or_insert_with(|| WorkbookAxisPool {
                        bounds,
                        basis,
                        ..Default::default()
                    });
                    target.members.extend(members);
                }
            }
            WorkbookAxisAction::Bounds {
                panel,
                axis,
                bounds,
                basis,
            } => {
                let pools = match axis {
                    WorkbookAxis::X => &mut self.x,
                    WorkbookAxis::Y => &mut self.y,
                };
                let pool = pools
                    .values_mut()
                    .find(|pool| pool.members.contains(&panel))
                    .ok_or("Workbook plot is not in an axis pool.")?;
                pool.bounds = bounds;
                pool.basis = bounds.and(basis);
            }
            WorkbookAxisAction::Resolve { .. } => unreachable!(),
        }
        self.validate(panels)
    }

    fn resolve(&self, panels: BTreeMap<String, [Option<WorkbookAxisDomain>; 2]>) -> Value {
        let mut ranges: BTreeMap<&str, [Option<AxisRange>; 2]> = BTreeMap::new();
        let mut incompatible: [Vec<&str>; 2] = Default::default();
        for (index, pools) in [&self.x, &self.y].into_iter().enumerate() {
            for (name, pool) in pools {
                let mut domains = pool.members.iter().filter_map(|id| {
                    panels.get(id)?[index]
                        .as_ref()
                        .filter(|domain| valid_axis_range(domain.bounds))
                });
                let Some(first) = domains.next() else {
                    continue;
                };
                let mut bounds = first.bounds;
                let compatible = domains.all(|domain| {
                    bounds[0] = bounds[0].min(domain.bounds[0]);
                    bounds[1] = bounds[1].max(domain.bounds[1]);
                    domain.logarithmic == first.logarithmic && domain.unit == first.unit
                });
                if !compatible || !valid_axis_range(bounds) {
                    incompatible[index].push(name);
                    continue;
                }
                let manual = pool.bounds.filter(|_| {
                    pool.basis.as_ref().is_none_or(|basis| {
                        basis.logarithmic == first.logarithmic && basis.unit == first.unit
                    })
                });
                for id in &pool.members {
                    if panels.get(id).is_some_and(|axes| {
                        axes[index]
                            .as_ref()
                            .is_some_and(|domain| valid_axis_range(domain.bounds))
                    }) {
                        ranges.entry(id).or_default()[index] = Some(manual.unwrap_or(bounds));
                    }
                }
            }
        }
        serde_json::json!({ "ranges": ranges, "incompatible": incompatible })
    }
}
