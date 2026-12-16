#[path = "niagara_lwc_emitter_bind_sm_mgr_g2d_reader_leak.rs"]
mod niagara_lwc_emitter_bind_sm_mgr_g2d_reader_leak;
use niagara::niagara_stateless_common::ENiagaraCoordinateSpace;
use niagara::niagara_stateless_emitter_data_build_context::FNiagaraStatelessEmitterDataBuildContext;
use niagara::niagara_stateless_module_acceleration_force as accel_mod;
use niagara::niagara_stateless_module_apply_owner_scale_to_attributes as owner_scale;
use niagara::niagara_stateless_module_calculate_accurate_velocity as calc_vel;
use niagara::niagara_stateless_module_gravity_force as grav_mod;

/// Execute unit tests for GravityForce, AccelerationForce, ApplyOwnerScaleToAttributes, and CalculateAccurateVelocity.
pub fn run() -> Result<(), String> {
    let g = grav_mod::UNiagaraStatelessModuleGravityForce::default();
    let mut gmin = [0.0; 3];
    let mut gmax = [0.0; 3];
    g.build_emitter_data(&mut gmin, &mut gmax);
    if gmin != [0.0, 0.0, -980.0] || gmax != [0.0, 0.0, -980.0] {
        return Err("GravityForce default range mismatch".to_string());
    }

    let a1 = accel_mod::UNiagaraStatelessModuleAccelerationForce {
        coordinate_space: ENiagaraCoordinateSpace::World,
        acceleration_min: [1.0, 2.0, 3.0],
        acceleration_max: [4.0, 5.0, 6.0],
        ..Default::default()
    };
    let mut space = ENiagaraCoordinateSpace::Simulation;
    let mut amin = [10.0, 0.0, 0.0];
    let mut amax = [10.0, 0.0, 0.0];
    a1.build_emitter_data(&mut space, &mut amin, &mut amax);
    if space != ENiagaraCoordinateSpace::World
        || amin != [11.0, 2.0, 3.0]
        || amax != [14.0, 5.0, 6.0]
    {
        return Err("AccelerationForce accumulation mismatch".to_string());
    }

    let mut ctx = FNiagaraStatelessEmitterDataBuildContext::default();
    let noop = owner_scale::UNiagaraStatelessModuleApplyOwnerScaleToAttributes {
        enabled: true,
        system_scale_data: owner_scale::FNiagaraStatelessSystemScaleBuildData::default(),
    };
    if noop.build_emitter_data(&mut ctx)?.is_some() {
        return Err("OwnerScale with no flags enabled should not allocate shared data".to_string());
    }
    let active = owner_scale::UNiagaraStatelessModuleApplyOwnerScaleToAttributes {
        enabled: true,
        system_scale_data: owner_scale::FNiagaraStatelessSystemScaleBuildData {
            scale_forces: true,
            scale_forces_amount: 0.5,
            ..Default::default()
        },
    };
    if active.build_emitter_data(&mut ctx)? != Some(0) {
        return Err("OwnerScale shared data allocation mismatch".to_string());
    }

    let cv = calc_vel::UNiagaraStatelessModuleCalculateAccurateVelocity::default();
    let mut v = vec![[0.0; 3]];
    let mut pv = vec![[0.0; 3]];
    cv.simulate_particles(
        &[[12.0, 6.0, 0.0]],
        &[[2.0, 1.0, 0.0]],
        10.0,
        &mut v,
        &mut pv,
    );
    if v[0] != [100.0, 50.0, 0.0] || pv[0] != v[0] {
        return Err(format!(
            "CalculateAccurateVelocity mismatch: v={v:?} pv={pv:?}"
        ));
    }
    niagara_lwc_emitter_bind_sm_mgr_g2d_reader_leak::run()?;
    Ok(())
}
