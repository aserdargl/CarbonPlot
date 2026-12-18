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
struct WorkbookPoolNavigation {
    panel: String,
    previous: [f64; 4],
    automatic: [f64; 4],
    local: Option<[f64; 4]>,
    bounds: Option<[f64; 4]>,
    linked: [bool; 2],
    basis: [Option<WorkbookAxisBasis>; 2],
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum WorkbookPanelAxes {
    Matrix {
        bounds: [AxisRange; 2],
        numeric: [bool; 2],
    },
    Cartesian {
        bounds: [f64; 4],
        chart_type: String,
        numeric_x: bool,
        log_x: bool,
        log_y: bool,
        y_break_mode: String,
        x_unit: String,
        y_unit: String,
    },
}

impl WorkbookPanelAxes {
    fn domains(self) -> ([f64; 4], [Option<WorkbookAxisDomain>; 2]) {
        fn domain(bounds: AxisRange, logarithmic: bool, unit: String) -> WorkbookAxisDomain {
            WorkbookAxisDomain {
                bounds,
                logarithmic,
                unit,
            }
        }
        match self {
            Self::Matrix {
                bounds: [x, y],
                numeric,
            } => (
                [x[0], x[1], y[0], y[1]],
                [
                    numeric[0].then(|| domain(x, false, String::new())),
                    numeric[1].then(|| domain(y, false, String::new())),
                ],
            ),
            Self::Cartesian {
                bounds: all @ [x0, x1, y0, y1],
                chart_type,
                numeric_x,
                log_x,
                log_y,
                y_break_mode,
                x_unit,
                y_unit,
            } => (
                all,
                [
                    (numeric_x && !matches!(chart_type.as_str(), "grouped_bar" | "stacked_bar"))
                        .then(|| domain([x0, x1], log_x, x_unit)),
                    (y_break_mode == "none")
                        .then(|| domain([y0, y1], log_y && chart_type != "stacked_bar", y_unit)),
                ],
            ),
        }
    }
}

impl LayoutCore {
    pub fn workbook_axis_pool_members(&self) -> Vec<&str> {
        if !self.document.enabled {
            return Vec::new();
        }
        [&self.document.axis_pools.x, &self.document.axis_pools.y]
            .into_iter()
            .flat_map(|pools| pools.values())
            .flat_map(|pool| pool.members.iter().map(String::as_str))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub fn resolve_workbook_panel_axes(&self, panels: Value) -> Result<Value> {
        let panels: BTreeMap<String, WorkbookPanelAxes> =
            serde_json::from_value(panels).map_err(message)?;
        let mut automatic = BTreeMap::new();
        let mut bases = BTreeMap::new();
        let mut domains = BTreeMap::new();
        for (identity, axes) in panels {
            let (bounds, axes) = axes.domains();
            let basis = axes.each_ref().map(|entry| {
                entry.as_ref().map(|axis| WorkbookAxisBasis {
                    logarithmic: axis.logarithmic,
                    unit: axis.unit.clone(),
                })
            });
            automatic.insert(identity.clone(), bounds);
            bases.insert(identity.clone(), basis);
            domains.insert(identity, axes);
        }
        let mut result = self.document.axis_pools.resolve(domains);
        result["automatic"] = serde_json::to_value(automatic).map_err(message)?;
        result["bases"] = serde_json::to_value(bases).map_err(message)?;
        Ok(result)
    }

    pub fn navigate_workbook_axis_pools(&mut self, request: Value) -> Result<Value> {
        let request: WorkbookPoolNavigation = serde_json::from_value(request).map_err(message)?;
        let current = request.local.unwrap_or(request.automatic);
        let mut local = current;
        let mut pools = None;
        for (index, (axis, basis)) in [WorkbookAxis::X, WorkbookAxis::Y]
            .into_iter()
            .zip(request.basis)
            .enumerate()
        {
            let offset = index * 2;
            let bounds = request
                .bounds
                .map(|values| [values[offset], values[offset + 1]]);
            let previous = [request.previous[offset], request.previous[offset + 1]];
            if request.linked[index] {
                if bounds != Some(previous) {
                    let candidate = pools.get_or_insert_with(|| self.document.axis_pools.clone());
                    candidate.apply(
                        WorkbookAxisAction::Bounds {
                            panel: request.panel.clone(),
                            axis,
                            bounds,
                            basis,
                        },
                        &self.document.panels,
                    )?;
                }
            } else if let Some(bounds) = bounds {
                local[offset..offset + 2].copy_from_slice(&bounds);
            }
        }
        let state = if let Some(pools) = pools {
            self.document.axis_pools = pools;
            Some(self.panel_state()?)
        } else {
            None
        };
        let bounds = request.bounds.and(if local == current {
            request.local
        } else {
            Some(local)
        });
        Ok(serde_json::json!({"bounds": bounds, "state": state}))
    }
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
