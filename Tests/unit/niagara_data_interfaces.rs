use niagara::audio_oscilloscope::{
    FNDIAudioOscilloscopeInstanceData, FNiagaraDataInterfaceAudioOscilloscope,
    sample_interleaved_audio_buffer,
};
use niagara::audio_spectrum::{
    FNDIAudioSpectrumInstanceData, FNiagaraDataInterfaceAudioSpectrum, sample_planar_audio_buffer,
};
use niagara::color_curve::FNiagaraDataInterfaceColorCurve;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::curl_noise::FNiagaraDataInterfaceCurlNoise;
use niagara::data_channel_variable_buffer::FNiagaraDataChannelVariableBuffer;
use niagara::deferred_method_queue::FNiagaraDeferredMethodQueue;
use niagara::emitter_properties::{
    FNDIEmitterPropertiesInstanceData, FNiagaraDataInterfaceEmitterProperties,
};
use niagara::grid2d::FNiagaraDataInterfaceGrid2DCollection;
use niagara::grid3d::{ESetResolutionMethod, FNiagaraDataInterfaceGrid3DCollection};
use niagara::mesh_common::{
    FMeshTriCoordinate, barycentric_interpolate, barycentric_interpolate_scalar,
    random_barycentric_coord,
};
use niagara::neighbor_grid3d::{
    FNDINeighborGrid3DInstanceData_GT, FNiagaraDataInterfaceNeighborGrid3D,
};
use niagara::resource_array_writer::FNiagaraResourceArrayWriter;
use niagara::simple_counter::{FNDISimpleCounterInstanceData, FNiagaraDataInterfaceSimpleCounter};
use niagara::simplex_noise::{jacobian_simplex_alu, simplex_noise_offset_from_seed};
use niagara::simulation_stage_base::FNiagaraSimulationStageGeneric;
use niagara::simulation_stage_compile_data::ENiagaraIterationSource;
use niagara::skeletal_mesh::{FNDISkeletalMesh_InstanceData, FNiagaraDataInterfaceSkeletalMesh};
use niagara::static_mesh::{FNDISectionInfo, FStaticMeshCpuHelper};
use niagara::system_properties::{
    FNDISystemPropertiesInstanceData, FNiagaraDataInterfaceSystemProperties,
};
use niagara::vector_vm::FVectorVMRandomStream;
use ue_core::transform::FTransform;

/// Compare two floats with a small tolerance.
fn close(left: f32, right: f32) -> bool {
    (left - right).abs() <= 1.0e-5 * (1.0 + left.abs().max(right.abs()))
}

/// Verify audio spectrum planar sampling and interface settings.
fn audio_spectrum() -> Result<(), String> {
    let interface = FNiagaraDataInterfaceAudioSpectrum::new();
    assert_eq!(interface.resolution, 512);
    assert!(close(interface.minimum_frequency, 55.0));
    assert!(close(interface.maximum_frequency, 10000.0));
    assert!(close(interface.noise_floor_db, -60.0));
    let channel_count = 2;
    let frame_count = 4;
    let samples = vec![0.0f32, 1.0, 2.0, 3.0, 10.0, 20.0, 30.0, 40.0];
    assert!(close(
        sample_planar_audio_buffer(&samples, channel_count, frame_count, 0, 0.5),
        1.5
    ));
    assert!(close(
        sample_planar_audio_buffer(&samples, channel_count, frame_count, 1, 0.5),
        25.0
    ));
    assert!(close(
        sample_planar_audio_buffer(&samples, channel_count, frame_count, 0, 1.0),
        3.0
    ));
    assert!(close(
        sample_planar_audio_buffer(&samples, channel_count, frame_count, 2, 0.5),
        0.0
    ));
    let mut instance_data = FNDIAudioSpectrumInstanceData::new(channel_count, frame_count);
    instance_data.data = samples;
    assert_eq!(instance_data.data.len(), 8);
    let mut copied = FNiagaraDataInterfaceAudioSpectrum::default();
    interface.copy_to(&mut copied);
    assert!(interface.equals(&copied));
    Ok(())
}

/// Verify audio oscilloscope interleaved sampling and interface settings.
fn audio_oscilloscope() -> Result<(), String> {
    let interface = FNiagaraDataInterfaceAudioOscilloscope::new();
    assert_eq!(interface.resolution, 512);
    assert!(close(interface.scope_in_milliseconds, 20.0));
    let channel_count = 2;
    let frame_count = 4;
    let samples = vec![0.0f32, 10.0, 1.0, 20.0, 2.0, 30.0, 3.0, 40.0];
    assert!(close(
        sample_interleaved_audio_buffer(&samples, channel_count, frame_count, 0, 0.5),
        1.5
    ));
    assert!(close(
        sample_interleaved_audio_buffer(&samples, channel_count, frame_count, 1, 0.5),
        25.0
    ));
    assert!(close(
        sample_interleaved_audio_buffer(&samples, channel_count, frame_count, 0, 1.0),
        3.0
    ));
    assert!(close(
        sample_interleaved_audio_buffer(&samples, channel_count, frame_count, 2, 0.5),
        0.0
    ));
    let mut instance_data = FNDIAudioOscilloscopeInstanceData::new(channel_count, frame_count);
    instance_data.data = samples;
    assert_eq!(instance_data.data.len(), 8);
    let mut copied = FNiagaraDataInterfaceAudioOscilloscope::default();
    interface.copy_to(&mut copied);
    assert!(interface.equals(&copied));
    Ok(())
}

/// Verify atomic simple counter operations and interface configuration.
fn simple_counter() -> Result<(), String> {
    let instance = FNDISimpleCounterInstanceData::new(5);
    assert_eq!(instance.get(), 5);
    instance.set(9);
    assert_eq!(instance.get(), 9);
    assert_eq!(instance.exchange(10), 9);
    assert_eq!(instance.get(), 10);
    assert_eq!(instance.add(2), 10);
    assert_eq!(instance.get(), 12);
    assert_eq!(instance.increment(), 12);
    assert_eq!(instance.get(), 13);
    assert_eq!(instance.decrement(), 13);
    assert_eq!(instance.get(), 12);
    assert_eq!(instance.subtract(4), 12);
    assert_eq!(instance.get(), 8);
    let mut interface = FNiagaraDataInterfaceSimpleCounter::new();
    interface.initial_value = 7;
    let mut copied = FNiagaraDataInterfaceSimpleCounter::default();
    interface.copy_to(&mut copied);
    assert!(interface.equals(&copied));
    assert_eq!(copied.initial_value, 7);
    Ok(())
}

/// Verify system properties bounds storage and interface identity.
fn system_properties() -> Result<(), String> {
    let mut instance = FNDISystemPropertiesInstanceData::new();
    assert_eq!(instance.get_bounds(), None);
    assert_eq!(instance.get_fixed_bounds(), None);
    instance.set_bounds(true, [-1.0, 2.0, 3.0], [4.0, 5.0, 6.0]);
    assert_eq!(
        instance.get_bounds(),
        Some(([-1.0, 2.0, 3.0], [4.0, 5.0, 6.0]))
    );
    instance.set_bounds(false, [0.0; 3], [0.0; 3]);
    assert_eq!(instance.get_bounds(), None);
    instance.set_fixed_bounds(true, [7.0, 8.0, 9.0], [10.0, 11.0, 12.0]);
    assert_eq!(
        instance.get_fixed_bounds(),
        Some(([7.0, 8.0, 9.0], [10.0, 11.0, 12.0]))
    );
    let interface = FNiagaraDataInterfaceSystemProperties::new();
    assert_eq!(interface, FNiagaraDataInterfaceSystemProperties);
    Ok(())
}

/// Verify emitter properties local-space and bounds storage.
fn emitter_properties() -> Result<(), String> {
    let mut instance = FNDIEmitterPropertiesInstanceData::new();
    assert!(!instance.local_space);
    assert_eq!(instance.get_bounds(), None);
    instance.local_space = true;
    instance.set_bounds(true, [-2.0, 0.0, 1.0], [2.0, 4.0, 5.0]);
    assert_eq!(
        instance.get_bounds(),
        Some(([-2.0, 0.0, 1.0], [2.0, 4.0, 5.0]))
    );
    instance.set_fixed_bounds(true, [3.0, 3.0, 3.0], [6.0, 6.0, 6.0]);
    assert_eq!(
        instance.get_fixed_bounds(),
        Some(([3.0, 3.0, 3.0], [6.0, 6.0, 6.0]))
    );
    instance.set_fixed_bounds(false, [0.0; 3], [0.0; 3]);
    assert_eq!(instance.get_fixed_bounds(), None);
    let interface = FNiagaraDataInterfaceEmitterProperties::new();
    assert_eq!(interface, FNiagaraDataInterfaceEmitterProperties);
    Ok(())
}

/// Verify neighbor grid CPU layout and cell-size update handling.
fn neighbor_grid3d() -> Result<(), String> {
    let interface = FNiagaraDataInterfaceNeighborGrid3D::new();
    assert_eq!(interface.max_neighbors_per_cell, 8);
    let mut instance = FNDINeighborGrid3DInstanceData_GT::new();
    assert_eq!(instance.num_cells, [0, 0, 0]);
    assert!(!instance.is_valid_layout());
    instance.num_cells = [2, 4, 5];
    instance.max_neighbors_per_cell = 4;
    instance.world_bbox_size = [10.0, 20.0, 30.0];
    instance.b_needs_realloc = true;
    assert!(instance.is_valid_layout());
    assert!(!interface.per_instance_tick_post_simulate(&mut instance));
    assert!(close(instance.cell_size, 5.0));
    assert!(!instance.b_needs_realloc);
    let other = FNiagaraDataInterfaceNeighborGrid3D::default();
    assert!(interface.equals(&other));
    Ok(())
}

/// Verify Niagara resource array writing, offsets and overwrite behavior.
fn resource_array_writer() -> Result<(), String> {
    let mut bytes = vec![1u8, 2];
    let mut writer = FNiagaraResourceArrayWriter::new(&mut bytes, true, true, "TestArchive");
    assert_eq!(writer.total_size(), 2);
    assert_eq!(writer.get_archive_name(), "FNiagaraResourceArrayWriter");
    assert!(writer.is_persistent());
    assert_eq!(writer.get_source_archive_name(), "TestArchive");
    writer
        .serialize(&[3, 4, 5])
        .map_err(|error| format!("Serialize append: {error}"))?;
    assert_eq!(writer.get_offset(), 5);
    drop(writer);
    assert_eq!(bytes, vec![1, 2, 3, 4, 5]);
    let mut overwriting = vec![1u8, 2, 3];
    {
        let mut writer = FNiagaraResourceArrayWriter::new(&mut overwriting, false, false, "");
        writer
            .serialize(&[9, 8])
            .map_err(|error| format!("Serialize overwrite: {error}"))?;
        assert_eq!(writer.get_offset(), 2);
    }
    assert_eq!(overwriting, vec![9, 8, 3]);
    Ok(())
}

/// Verify mesh triangle coordinates, random barycentric weights and interpolation.
fn mesh_common() -> Result<(), String> {
    let default_coord = FMeshTriCoordinate::default();
    assert_eq!(default_coord.tri, -1);
    assert_eq!(default_coord.bary_coord, [0.0, 0.0, 0.0]);
    let coordinate = FMeshTriCoordinate::new(3, [0.25, 0.5, 0.25]);
    assert_eq!(coordinate.tri, 3);
    let mut rng = FVectorVMRandomStream::new(1234);
    let bary = random_barycentric_coord(&mut rng);
    assert!(bary.iter().all(|value| (0.0..=1.0).contains(value)));
    assert!(close(bary[0] + bary[1] + bary[2], 1.0));
    assert!(close(
        barycentric_interpolate_scalar(bary, 2.0, 4.0, 8.0),
        2.0 * bary[0] + 4.0 * bary[1] + 8.0 * bary[2]
    ));
    let interpolated =
        barycentric_interpolate([0.5, 0.25, 0.25], [1.0, 2.0], [3.0, 4.0], [5.0, 6.0]);
    assert!(close(interpolated[0], 2.5));
    assert!(close(interpolated[1], 3.5));
    Ok(())
}

/// Verify simplex noise offset and Jacobian determinism.
fn simplex_noise() -> Result<(), String> {
    let first = simplex_noise_offset_from_seed(0);
    let second = simplex_noise_offset_from_seed(0);
    assert_eq!(first, second);
    let other = simplex_noise_offset_from_seed(7);
    assert_ne!(first, other);
    for value in first.iter().chain(other.iter()) {
        assert!(value.is_finite());
    }
    let jacobian = jacobian_simplex_alu([0.37, 0.11, 0.73]);
    for row in 0..3 {
        for column in 0..4 {
            assert!(jacobian.element(row, column).is_finite());
        }
    }
    Ok(())
}

/// Verify curl noise seeding, sampling and interface copying.
fn curl_noise() -> Result<(), String> {
    let mut interface = FNiagaraDataInterfaceCurlNoise::new();
    assert_eq!(
        interface.offset_from_seed,
        simplex_noise_offset_from_seed(0)
    );
    let point = [0.37f32, 0.11, 0.73];
    let shifted = [
        point[0] + interface.offset_from_seed[0],
        point[1] + interface.offset_from_seed[1],
        point[2] + interface.offset_from_seed[2],
    ];
    let jacobian = jacobian_simplex_alu(shifted);
    let expected = [
        jacobian.element(1, 2) - jacobian.element(2, 1),
        jacobian.element(2, 0) - jacobian.element(0, 2),
        jacobian.element(0, 1) - jacobian.element(1, 0),
    ];
    let actual = interface.sample_field(point);
    for index in 0..3 {
        assert!(close(actual[index], expected[index]));
    }
    interface.set_seed(7);
    assert_eq!(
        interface.offset_from_seed,
        simplex_noise_offset_from_seed(7)
    );
    let mut copy = FNiagaraDataInterfaceCurlNoise::new();
    interface.copy_to(&mut copy);
    assert!(interface.equals(&copy));
    let proxy = interface.create_proxy();
    assert_eq!(proxy.get_offset_from_seed(), interface.offset_from_seed);
    Ok(())
}

/// Verify four-channel LUT clamping and interpolation.
fn color_curve() -> Result<(), String> {
    let mut curve = FNiagaraDataInterfaceColorCurve::default();
    assert_eq!(curve.sample_curve(0.5), [0.0; 4]);
    curve.set_lut(
        0.0,
        1.0,
        vec![10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0],
    )?;
    assert_eq!(curve.num_samples(), 2);
    assert_eq!(curve.sample_curve(-1.0), [10.0, 20.0, 30.0, 40.0]);
    assert_eq!(curve.sample_curve(0.0), [10.0, 20.0, 30.0, 40.0]);
    assert_eq!(curve.sample_curve(0.5), [30.0, 40.0, 50.0, 60.0]);
    assert_eq!(curve.sample_curve(1.0), [50.0, 60.0, 70.0, 80.0]);
    assert_eq!(curve.sample_curve(2.0), [50.0, 60.0, 70.0, 80.0]);
    let mut copy = FNiagaraDataInterfaceColorCurve::default();
    curve.copy_to(&mut copy);
    assert!(curve.equals(&copy));
    assert!(curve.set_lut(0.0, 1.0, vec![1.0, 2.0]).is_err());
    Ok(())
}

/// Verify two-dimensional grid resolution, scaling and attribute lookup.
fn grid_2d_collection() -> Result<(), String> {
    let mut interface = FNiagaraDataInterfaceGrid2DCollection::new();
    interface.num_cells_x = 10;
    interface.num_cells_y = 20;
    interface.world_bbox_size = [100.0, 200.0];
    let mut instance = interface.init_per_instance_data(1.0);
    assert_eq!(instance.get_num_cells(), [10, 20]);
    assert_eq!(instance.get_cell_size(), [10.0, 10.0]);
    instance.vars.push(FNiagaraVariableBase {
        name: "MyVector".into(),
        type_name: "Vector4".into(),
        ..FNiagaraVariableBase::default()
    });
    instance.offsets.push(4);
    assert_eq!(instance.find_attribute_index_by_name("MyVector", 4), 4);
    assert_eq!(instance.find_attribute_index_by_name("MyVector", 2), -1);
    assert!(interface.set_num_cells(&mut Some(instance), 2, 4, true, 2.0));
    let mut instance = Some(interface.init_per_instance_data(1.0));
    interface.set_num_cells(&mut instance, 2, 4, true, 2.0);
    let Some(data) = instance.as_mut() else {
        return Err("Missing grid instance data".into());
    };
    assert_eq!(data.get_num_cells(), [4, 8]);
    interface.per_instance_tick_post_simulate(data);
    assert_eq!(data.get_cell_size(), [25.0, 25.0]);
    let mut max_axis = FNiagaraDataInterfaceGrid2DCollection::new();
    max_axis.set_grid_from_max_axis = true;
    max_axis.num_cells_max_axis = 10;
    max_axis.world_bbox_size = [10.0, 5.0];
    let instance = max_axis.init_per_instance_data(1.0);
    assert_eq!(instance.get_num_cells(), [10, 5]);
    assert_eq!(max_axis.get_texture_size(&instance), [10, 5]);
    Ok(())
}

/// Verify three-dimensional grid resolution and float index mapping.
fn grid_3d_collection() -> Result<(), String> {
    let mut interface = FNiagaraDataInterfaceGrid3DCollection::new();
    interface.set_resolution_method = ESetResolutionMethod::MaxAxis;
    interface.num_cells_max_axis = 10;
    interface.world_bbox_size = [10.0, 5.0, 2.0];
    let instance = interface.init_per_instance_data(1.0);
    assert_eq!(instance.get_num_cells(), [10, 5, 2]);
    assert_eq!(instance.get_cell_size(), [1.0; 3]);
    assert_eq!(instance.get_world_bbox_size(), [10.0, 5.0, 2.0]);
    assert_eq!(
        instance.unit_to_float_index([0.5, 0.0, 1.0]),
        [4.5, -0.5, 1.5]
    );
    let mut interface = FNiagaraDataInterfaceGrid3DCollection::new();
    interface.set_resolution_method = ESetResolutionMethod::Independent;
    interface.num_cells = [4, 6, 8];
    interface.world_bbox_size = [8.0, 12.0, 16.0];
    let mut instance = interface.init_per_instance_data(1.0);
    assert_eq!(instance.get_cell_size(), [2.0; 3]);
    let mut slot = Some(instance);
    assert!(interface.set_num_cells(&mut slot, [2, 3, 4], true, 1.0));
    let Some(data) = slot.as_mut() else {
        return Err("Missing grid 3D instance".into());
    };
    interface.per_instance_tick_post_simulate(data);
    assert_eq!(data.get_cell_size(), [4.0, 4.0, 4.0]);
    instance = slot.take().unwrap_or_default();
    assert_eq!(instance.get_num_cells(), [2, 3, 4]);
    Ok(())
}

/// Verify static mesh vertex and triangle accessors.
fn static_mesh() -> Result<(), String> {
    let mut helper = FStaticMeshCpuHelper::new();
    helper.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    helper.tangent_bases = vec![
        niagara::static_mesh::FNDITangentBasis::identity(),
        niagara::static_mesh::FNDITangentBasis::identity(),
        niagara::static_mesh::FNDITangentBasis::identity(),
    ];
    helper.uvs = vec![vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]];
    helper.colors = vec![
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
    ];
    helper.indices = vec![0, 1, 2];
    helper.sections = vec![FNDISectionInfo {
        first_triangle: 0,
        num_triangles: 1,
        prob: 1.0,
        alias: 0,
    }];
    helper.delta_seconds = 0.5;
    assert_eq!(helper.get_num_triangles(), 1);
    assert_eq!(helper.get_num_position_vertices(), 3);
    assert_eq!(helper.get_triangle_indices(0), [0, 1, 2]);
    let bary = [0.5, 0.25, 0.25];
    let position = helper.get_triangle_position(bary, [0, 1, 2]);
    assert!(close(position[0], 0.25) && close(position[1], 0.25));
    let uv = helper.get_triangle_uv(bary, [0, 1, 2], 0);
    assert!(close(uv[0], 0.25) && close(uv[1], 0.25));
    let color = helper.get_triangle_color(bary, [0, 1, 2]);
    assert!(close(color[0], 0.5) && close(color[1], 0.25) && close(color[2], 0.25));
    helper.build_area_weighted_samplers();
    helper.b_cpu_uniformly_distributed_sampling = true;
    let mut rng = FVectorVMRandomStream::new(1234);
    assert_eq!(helper.random_uniform_triangle(&mut rng), 0);
    let bary = FStaticMeshCpuHelper::random_barycentric_coord(&mut rng);
    assert!(close(bary[0] + bary[1] + bary[2], 1.0));
    assert_eq!(helper.get_inv_delta_seconds(), 2.0);
    let mut transformed = FStaticMeshCpuHelper::new();
    transformed.positions = vec![[0.0, 0.0, 0.0]];
    transformed.transform[12] = 3.0;
    assert_eq!(transformed.get_position(0), [3.0, 0.0, 0.0]);
    Ok(())
}

/// Verify skeletal mesh bone, vertex and socket sampling.
fn skeletal_mesh() -> Result<(), String> {
    let mut interface = FNiagaraDataInterfaceSkeletalMesh::new();
    let mut bone0 = FTransform::identity();
    bone0.translation = [1.0, 2.0, 3.0];
    let mut bone1 = FTransform::identity();
    bone1.translation = [4.0, 5.0, 6.0];
    let mut previous = FTransform::identity();
    previous.translation = [0.0, 0.0, 0.0];
    let instance = interface.get_instance_data_mut();
    instance.bone_transforms = vec![bone0, bone1];
    instance.previous_bone_transforms = vec![previous, previous];
    instance.bone_names = vec!["Root".into(), "Leaf".into()];
    instance.positions = vec![[0.0, 0.0, 0.0], [1.0, 2.0, 3.0], [2.0, 4.0, 6.0]];
    instance.indices = vec![0, 1, 2];
    instance.sockets = vec![FTransform::identity()];
    let mut mesh_transform = FTransform::identity();
    mesh_transform.translation = [10.0, 0.0, 0.0];
    instance.transform = mesh_transform;
    instance.previous_transform = FTransform::identity();
    instance.delta_seconds = 0.5;
    assert_eq!(instance.get_num_bones(), 2);
    assert_eq!(instance.get_num_vertices(), 3);
    assert_eq!(instance.get_num_triangles(), 1);
    assert_eq!(instance.get_num_sockets(), 1);
    assert!(instance.is_valid_bone(1));
    assert!(!instance.is_valid_bone(2));
    assert_eq!(instance.get_bone_position(1), [4.0, 5.0, 6.0]);
    assert_eq!(instance.get_bone_velocity(1), [8.0, 10.0, 12.0]);
    assert_eq!(instance.get_vertex_position(1), [11.0, 2.0, 3.0]);
    assert_eq!(instance.get_triangle_indices(0), [0, 1, 2]);
    assert_eq!(instance.get_socket_transform(0), FTransform::identity());
    let mut rng = FVectorVMRandomStream::new(99);
    let bone = instance.random_bone(&mut rng);
    assert!((0..2).contains(&bone));
    assert!((0..1).contains(&instance.random_triangle(&mut rng)));
    instance.filtered_bone_indices = vec![1];
    assert_eq!(instance.random_bone(&mut rng), 1);
    let bary = FNDISkeletalMesh_InstanceData::random_barycentric_coord(&mut rng);
    assert!(close(bary[0] + bary[1] + bary[2], 1.0));
    Ok(())
}

/// Verify simulation stage compile data generation.
fn simulation_stage() -> Result<(), String> {
    let mut stage = FNiagaraSimulationStageGeneric::default();
    stage.base.simulation_stage_name = "MyStage".into();
    stage.base.b_enabled = false;
    assert!(!stage.base.is_enabled());
    stage.iteration_source = ENiagaraIterationSource::DirectSet;
    stage.num_iterations.default_value = 3;
    stage.num_iterations.resolved_parameter = "MyIterations".into();
    stage.element_count_x.default_value = 8;
    stage.element_count_y.default_value = 4;
    stage.element_count_z.default_value = 2;
    stage.b_disable_partial_particle_update = true;
    stage.b_particle_iteration_state_enabled = true;
    stage.particle_iteration_state_binding.bound_variable.name = "Particles.StateIndex".into();
    let data = stage.fill_compilation_data([1, 2, 3, 4]);
    assert_eq!(data.stage_name, "MyStage");
    assert_eq!(data.stage_guid, [1, 2, 3, 4]);
    assert_eq!(data.num_iterations, 3);
    assert_eq!(data.num_iterations_binding, "MyIterations");
    assert_eq!(data.element_count, [8, 4, 2]);
    assert_eq!(
        data.iteration_source_type,
        ENiagaraIterationSource::DirectSet
    );
    assert!(!data.partial_particle_update);
    assert_eq!(data.particle_iteration_state_binding, "StateIndex");
    stage.iteration_source = ENiagaraIterationSource::DataInterface;
    stage.data_interface.bound_variable.name = "MyGrid".into();
    let data = stage.fill_compilation_data([1, 2, 3, 4]);
    assert_eq!(data.iteration_data_interface, "MyGrid");
    Ok(())
}

struct FTestGraphCachedData;

impl niagara::graph_cached_data_base::FNiagaraGraphCachedDataBase for FTestGraphCachedData {}

struct FTestSharedData {
    invalidated: std::sync::atomic::AtomicBool,
}

impl niagara::niagara_data_manager::INiagaraSharedData for FTestSharedData {
    /// Return whether this test shared data was invalidated.
    fn is_invalidated(&self) -> bool {
        self.invalidated.load(std::sync::atomic::Ordering::Relaxed)
    }
}

struct FTestMessage;

impl niagara::niagara_message_store::INiagaraMessageDataBase for FTestMessage {
    /// Treat all test messages as equal.
    fn equals(&self, _other: &dyn niagara::niagara_message_store::INiagaraMessageDataBase) -> bool {
        true
    }
}

/// Verify vector and vector-2D curve LUT construction and sampling.
fn vector_curves() -> Result<(), String> {
    use niagara::niagara_data_interface_vector_curve::{
        FCurveKey, FRichCurve, UNiagaraDataInterfaceVectorCurve,
    };
    use niagara::niagara_data_interface_vector2d_curve::UNiagaraDataInterfaceVector2DCurve;
    let mut curve = UNiagaraDataInterfaceVectorCurve::new();
    curve.x_curve = FRichCurve {
        keys: vec![
            FCurveKey {
                time: 0.0,
                value: 0.0,
            },
            FCurveKey {
                time: 1.0,
                value: 1.0,
            },
        ],
    };
    curve.y_curve = FRichCurve {
        keys: vec![
            FCurveKey {
                time: 0.0,
                value: 0.0,
            },
            FCurveKey {
                time: 1.0,
                value: 2.0,
            },
        ],
    };
    curve.z_curve = FRichCurve {
        keys: vec![
            FCurveKey {
                time: 0.0,
                value: 1.0,
            },
            FCurveKey {
                time: 1.0,
                value: 1.0,
            },
        ],
    };
    curve.update_time_ranges();
    assert_eq!(curve.build_lut(2), vec![0.0, 0.0, 1.0, 1.0, 2.0, 1.0]);
    curve.base.shader_lut = curve.build_lut(2);
    curve.base.lut_num_samples_minus_one = 1.0;
    let sampled = curve.sample_curve_internal(0.5).unwrap_or([0.0; 3]);
    assert!((sampled[0] - 0.5).abs() < 1.0e-5);
    assert!((sampled[1] - 1.0).abs() < 1.0e-5);
    assert!((sampled[2] - 1.0).abs() < 1.0e-5);
    let mut curve2d = UNiagaraDataInterfaceVector2DCurve::new();
    curve2d.x_curve = FRichCurve {
        keys: vec![
            FCurveKey {
                time: 0.0,
                value: 1.0,
            },
            FCurveKey {
                time: 1.0,
                value: 3.0,
            },
        ],
    };
    curve2d.y_curve = FRichCurve {
        keys: vec![
            FCurveKey {
                time: 0.0,
                value: 2.0,
            },
            FCurveKey {
                time: 1.0,
                value: 4.0,
            },
        ],
    };
    curve2d.update_time_ranges();
    assert_eq!(curve2d.build_lut(2), vec![1.0, 2.0, 3.0, 4.0]);
    curve2d.base.shader_lut = curve2d.build_lut(2);
    curve2d.base.lut_num_samples_minus_one = 1.0;
    let sampled2d = curve2d.sample_curve_internal(0.5).unwrap_or([0.0; 2]);
    assert!((sampled2d[0] - 2.0).abs() < 1.0e-5);
    Ok(())
}

/// Verify stateless noise LUT row layout and global singleton.
fn stateless_noise_lut() -> Result<(), String> {
    use niagara::niagara_stateless_noise_lut::FNoiseLUT;
    let lut = FNoiseLUT::new(2, 4, 0.1);
    assert_eq!(lut.get_num_rows(), 2);
    assert_eq!(lut.get_row_width(), 4);
    assert_eq!(lut.get_cpu_data().len(), 8);
    assert_eq!(lut.get_cpu_data()[0], [0.0, 0.0, 0.0]);
    assert_eq!(lut.get_cpu_data()[4], [0.0, 0.0, 0.0]);
    assert!(
        lut.get_cpu_data()
            .iter()
            .any(|value| value[0] != 0.0 || value[1] != 0.0 || value[2] != 0.0)
    );
    let global = FNoiseLUT::get_global_lut();
    assert_eq!(global.get_num_rows(), 32);
    assert_eq!(global.get_row_width(), 64);
    assert!(std::ptr::eq(global, FNoiseLUT::get_global_lut()));
    Ok(())
}

/// Verify validation rule scope filtering and analytics plugin classification.
fn validation_and_analytics() -> Result<(), String> {
    use niagara::niagara_analytics::is_plugin_asset;
    use niagara::niagara_analytics::record_event;
    use niagara::niagara_validation_rule::{
        ENiagaraValidationScope, FNiagaraValidationContext, UNiagaraValidationRule,
    };
    let rule = UNiagaraValidationRule::default();
    assert!(rule.is_enabled());
    assert!(!rule.should_run("/Engine/BasicShapes/Cube"));
    assert!(rule.should_run("/Game/Effects/Fire"));
    let all_content = UNiagaraValidationRule {
        scope: ENiagaraValidationScope::AllContent,
        ..UNiagaraValidationRule::default()
    };
    assert!(all_content.should_run("/Engine/BasicShapes/Cube"));
    let disabled = UNiagaraValidationRule {
        b_is_config_disabled: true,
        ..UNiagaraValidationRule::default()
    };
    assert!(!disabled.should_run("/Game/Effects/Fire"));
    UNiagaraValidationRule::set_content_scope_enabled(false);
    assert!(rule.should_run("/Engine/BasicShapes/Cube"));
    UNiagaraValidationRule::set_content_scope_enabled(true);
    rule.check_validity(&FNiagaraValidationContext::default());
    assert!(is_plugin_asset("/Niagara/Emitters/Fire"));
    assert!(!is_plugin_asset("/Game/Effects/Fire"));
    record_event("/Niagara/Test", &[]);
    Ok(())
}

/// Verify solo-reason formatting and message store dismissal behavior.
fn solo_reason_and_message_store() -> Result<(), String> {
    use niagara::niagara_message_store::FNiagaraMessageStore;
    use niagara::niagara_solo_reason_enum::{ENiagaraSoloReason, lex_to_string};
    use std::sync::Arc;
    assert_eq!(lex_to_string(ENiagaraSoloReason::NONE), "None");
    let reasons = ENiagaraSoloReason::FORCE_SOLO
        .union(ENiagaraSoloReason::SIM_CACHE)
        .union(ENiagaraSoloReason::AWAITING_ACTIVATION);
    assert_eq!(
        lex_to_string(reasons),
        "ForceSolo|SimCache|AwaitingActivation"
    );
    assert_eq!(lex_to_string(ENiagaraSoloReason(1 << 8)), "Unknown(0x0100)");
    let mut store = FNiagaraMessageStore::new();
    store.add_message(1, Arc::new(FTestMessage));
    store.add_message(1, Arc::new(FTestMessage));
    assert_eq!(store.get_messages().len(), 1);
    store.add_message(2, Arc::new(FTestMessage));
    assert_eq!(store.get_messages().len(), 2);
    store.dismiss_message(1);
    assert!(store.is_message_dismissed(1));
    assert!(store.has_dismissed_messages());
    store.remove_message(1);
    assert!(!store.is_message_dismissed(1));
    store.clear_dismissed_messages();
    assert_eq!(store.get_messages().len(), 1);
    Ok(())
}

/// Verify curve LUT building, optimization, time mapping and GPU caching.
fn curve_base() -> Result<(), String> {
    use niagara::niagara_data_interface_curve_base::UNiagaraDataInterfaceCurveBase;
    let mut curve = UNiagaraDataInterfaceCurveBase::new(1);
    curve.update_lut(|samples| {
        (0..samples)
            .map(|index| index as f32 / (samples - 1).max(1) as f32)
            .collect()
    });
    assert!(!curve.shader_lut.is_empty());
    assert!(curve.lut_num_samples_minus_one >= 1.0);
    curve.set_default_lut();
    assert!(curve.compare_luts(&[0.0]));
    let normalized = curve.normalize_time(0.25);
    assert!((curve.unnormalize_time(normalized) - 0.25).abs() < 1.0e-6);
    curve.shader_lut = vec![1.0, 2.0];
    let mut buffers = niagara::niagara_system_static_buffers::FNiagaraSystemStaticBuffers::new();
    let offset = curve.cache_static_buffers(&mut buffers, false, true);
    assert_eq!(offset, 0);
    assert_eq!(buffers.get_gpu_float_resource(), &[1.0, 2.0]);
    Ok(())
}

/// Verify cooked script bindings are validated against both parameter arrays.
fn script_runtime_cooked_data() -> Result<(), String> {
    use niagara::niagara_script_runtime_cooked_data::{
        FNiagaraBoundParameter, FNiagaraScriptRuntimeCookedData,
    };
    let mut cooked = FNiagaraScriptRuntimeCookedData {
        cooked_execution_parameter_store: vec![0; 32],
        ..FNiagaraScriptRuntimeCookedData::default()
    };
    cooked
        .cooked_rapid_iteration_bindings
        .push(FNiagaraBoundParameter {
            parameter_size: 8,
            src_offset: 0,
            dest_offset: 24,
        });
    assert!(cooked.validate_with_script(16));
    assert!(!cooked.validate_with_script(7));
    cooked.cooked_rapid_iteration_bindings[0].dest_offset = 25;
    assert!(!cooked.validate_with_script(16));
    Ok(())
}

/// Verify Niagara data channel publish and update context defaults.
fn data_channel_requests() -> Result<(), String> {
    use niagara::niagara_data_channel_common::FNiagaraDataChannelUpdateContext;
    use niagara::niagara_data_channel_publish_request::FNiagaraDataChannelPublishRequest;
    use std::sync::Arc;
    let request = FNiagaraDataChannelPublishRequest::default();
    assert!(request.data.is_none());
    assert!(!request.b_visible_to_game);
    assert!(!request.b_visible_to_cpu_sims);
    assert!(!request.b_visible_to_gpu_sims);
    assert_eq!(request.lwc_tile, [0.0, 0.0, 0.0]);
    let data = Arc::new(7u32);
    let request = FNiagaraDataChannelPublishRequest::with_visibility(
        Some(data),
        true,
        true,
        false,
        [1.0, 2.0, 3.0],
    );
    assert!(request.b_visible_to_game);
    assert!(request.b_visible_to_cpu_sims);
    assert!(!request.b_visible_to_gpu_sims);
    assert_eq!(
        request
            .data
            .as_ref()
            .and_then(|value| value.downcast_ref::<u32>()),
        Some(&7)
    );
    assert_eq!(request.lwc_tile, [1.0, 2.0, 3.0]);
    let context = FNiagaraDataChannelUpdateContext::new(None, 1, 4, 3);
    assert_eq!(context.first_new_data_index, 1);
    assert_eq!(context.last_new_data_index, 4);
    assert_eq!(context.new_element_count, 3);
    Ok(())
}

/// Verify Niagara data channel variable type conversion rules.
fn data_channel_variable() -> Result<(), String> {
    use niagara::niagara_data_channel_variable::{
        FNiagaraDataChannelVariable, FNiagaraTypeDefinition,
    };
    assert_eq!(
        FNiagaraDataChannelVariable::to_data_channel_type(FNiagaraTypeDefinition::Vec3),
        FNiagaraTypeDefinition::Vector
    );
    assert_eq!(
        FNiagaraDataChannelVariable::to_data_channel_type(FNiagaraTypeDefinition::Float),
        FNiagaraTypeDefinition::Double
    );
    assert_eq!(
        FNiagaraDataChannelVariable::to_data_channel_type(FNiagaraTypeDefinition::Quat),
        FNiagaraTypeDefinition::Quat
    );
    assert!(FNiagaraDataChannelVariable::is_allowed_type(
        FNiagaraTypeDefinition::Vector
    ));
    assert!(!FNiagaraDataChannelVariable::is_allowed_type(
        FNiagaraTypeDefinition::Half
    ));
    assert!(!FNiagaraDataChannelVariable::is_allowed_type(
        FNiagaraTypeDefinition::DataInterface
    ));
    let mut variable = FNiagaraDataChannelVariable {
        type_definition: FNiagaraTypeDefinition::Vec3,
        version: 1,
    };
    variable.fix_up_loaded_type();
    assert_eq!(variable.type_definition, FNiagaraTypeDefinition::Vector);
    Ok(())
}

/// Verify Niagara built-in event names and collision payload defaults.
fn niagara_events() -> Result<(), String> {
    use niagara::niagara_events::{
        FNiagaraCollisionEventPayload, NIAGARA_BUILTIN_EVENTNAME_COLLISION,
        NIAGARA_BUILTIN_EVENTNAME_DEATH, NIAGARA_BUILTIN_EVENTNAME_SPAWN,
        UNiagaraEventReceiverEmitterAction_SpawnParticles,
    };
    assert_eq!(
        NIAGARA_BUILTIN_EVENTNAME_COLLISION,
        "NiagaraSystem_Collision"
    );
    assert_eq!(NIAGARA_BUILTIN_EVENTNAME_SPAWN, "Spawn");
    assert_eq!(NIAGARA_BUILTIN_EVENTNAME_DEATH, "Death");
    let payload = FNiagaraCollisionEventPayload::default();
    assert_eq!(payload.collision_pos, [0.0, 0.0, 0.0]);
    assert_eq!(payload.particle_index, 0);
    let mut action = UNiagaraEventReceiverEmitterAction_SpawnParticles { num_particles: 4 };
    action.perform_action();
    Ok(())
}

/// Verify Niagara data manager registration and invalid-data cleanup.
fn data_manager() -> Result<(), String> {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    let mut manager = niagara::niagara_data_manager::UNiagaraDataManager::new();
    assert!(!manager.is_initialized());
    manager
        .init()
        .map_err(|error| format!("Initialize manager: {error}"))?;
    assert!(manager.is_initialized());
    let shared = Arc::new(FTestSharedData {
        invalidated: AtomicBool::new(false),
    });
    let shared_trait: Arc<dyn niagara::niagara_data_manager::INiagaraSharedData> = shared.clone();
    manager
        .register_referencing_system(11, Arc::clone(&shared_trait))
        .map_err(|error| format!("Register shared data: {error}"))?;
    manager
        .register_referencing_system(11, Arc::clone(&shared_trait))
        .map_err(|error| format!("Register duplicate shared data: {error}"))?;
    assert_eq!(manager.get_num_components(), 1);
    assert_eq!(manager.get_num_shared_data(11), 1);
    shared
        .invalidated
        .store(true, std::sync::atomic::Ordering::Relaxed);
    manager.end_frame();
    assert_eq!(manager.get_num_components(), 0);
    manager.on_referencing_system_finished(11);
    assert_eq!(manager.get_num_components(), 0);
    Ok(())
}

/// Verify Niagara static float buffer deduplication.
fn system_static_buffers() -> Result<(), String> {
    let mut buffers = niagara::niagara_system_static_buffers::FNiagaraSystemStaticBuffers::new();
    assert_eq!(buffers.add_cpu_data(&[1.0, 2.0, 3.0]), 0);
    assert_eq!(buffers.add_cpu_data(&[2.0, 3.0]), 1);
    assert_eq!(buffers.add_cpu_data(&[4.0]), 3);
    assert_eq!(buffers.get_cpu_float_buffer(), &[1.0, 2.0, 3.0, 4.0]);
    assert_eq!(buffers.add_gpu_data(&[5.0, 6.0]), 0);
    assert_eq!(buffers.add_gpu_data(&[6.0]), 1);
    assert_eq!(buffers.get_gpu_float_resource(), &[5.0, 6.0]);
    buffers.finalize();
    assert!(buffers.is_finalized());
    Ok(())
}

/// Verify Niagara ID arrays and compile-time defines.
fn array_niagara_id() -> Result<(), String> {
    use niagara::array_niagara_id::{FNiagaraID, UNiagaraDataInterfaceArrayNiagaraID};
    let mut ids = UNiagaraDataInterfaceArrayNiagaraID::new();
    ids.set_variant_array_data(&[FNiagaraID {
        index: 3,
        acquire_tag: 9,
    }]);
    assert_eq!(ids.get_array_reference().len(), 1);
    assert_eq!(ids.get_array_reference()[0].index, 3);
    assert_eq!(ids.get_array_reference()[0].acquire_tag, 9);
    Ok(())
}

/// Verify Niagara tick behavior and graph cache default behavior.
fn graph_cache_and_tick_behavior() -> Result<(), String> {
    use niagara::graph_cached_data_base::FNiagaraGraphCachedDataBase;
    assert_eq!(
        niagara::tick_behavior::ENiagaraTickBehavior::default(),
        niagara::tick_behavior::ENiagaraTickBehavior::UsePrereqs
    );
    let cache = FTestGraphCachedData;
    let mut variables = Vec::new();
    cache.get_static_variables(&mut variables);
    assert!(variables.is_empty());
    Ok(())
}

/// Verify typed Niagara array data interfaces store and expose values.
fn array_data_interfaces() -> Result<(), String> {
    let mut floats = niagara::array_float::UNiagaraDataInterfaceArrayFloat::new();
    floats.set_variant_array_data(&[1.0, 2.0]);
    floats.set_variant_array_value(2, 3.0, true);
    assert_eq!(floats.get_array_reference(), &[1.0, 2.0, 3.0]);
    floats.set_variant_array_value(4, 5.0, false);
    assert_eq!(floats.get_array_reference(), &[1.0, 2.0, 3.0]);
    let mut vectors = niagara::array_float::UNiagaraDataInterfaceArrayFloat3::new();
    vectors.set_variant_array_data(&[[1.0, 2.0, 3.0]]);
    assert_eq!(vectors.get_array_reference(), &[[1.0, 2.0, 3.0]]);
    let mut colors = niagara::array_float::UNiagaraDataInterfaceArrayColor::new();
    colors.set_variant_array_data(&[[1.0, 0.0, 0.0, 1.0]]);
    assert_eq!(colors.get_array_reference().len(), 1);
    let mut ints = niagara::array_int::UNiagaraDataInterfaceArrayInt32::new();
    ints.set_variant_array_data(&[4, 5]);
    ints.set_variant_array_value(2, 6, true);
    assert_eq!(ints.get_array_reference(), &[4, 5, 6]);
    let mut bytes = niagara::array_int::UNiagaraDataInterfaceArrayUInt8::new();
    bytes.set_variant_array_data(&[1, 2, 3]);
    assert_eq!(bytes.get_array_reference(), &[1, 2, 3]);
    let mut bools = niagara::array_int::UNiagaraDataInterfaceArrayBool::new();
    bools.set_variant_array_data(&[true, false]);
    assert_eq!(bools.get_array_reference(), &[true, false]);
    Ok(())
}

/// Verify deferred methods execute in order and clear after execution.
fn deferred_method_queue() -> Result<(), String> {
    use std::cell::Cell;
    use std::rc::Rc;
    let mut queue = FNiagaraDeferredMethodQueue::new();
    let counter = Rc::new(Cell::new(0u32));
    let first = Rc::clone(&counter);
    queue.enqueue(move || first.set(first.get() + 1));
    let second = Rc::clone(&counter);
    queue.enqueue(move || second.set(second.get() + 10));
    assert_eq!(queue.num(), 2);
    queue.execute_and_clear();
    assert_eq!(counter.get(), 11);
    assert!(queue.is_empty());
    queue.execute_and_clear();
    assert_eq!(counter.get(), 11);
    Ok(())
}

/// Verify data channel buffer frame swaps and element byte access.
fn data_channel_variable_buffer() -> Result<(), String> {
    let mut buffer = FNiagaraDataChannelVariableBuffer::new();
    buffer.init_with_size(4);
    buffer.set_num(2);
    assert_eq!(buffer.num(), 2);
    assert_eq!(buffer.get_element_size(), 4);
    assert!(buffer.write_bytes(1, &[1, 2, 3, 4]));
    assert!(!buffer.write_bytes(2, &[1, 2, 3, 4]));
    let mut output = [0u8; 4];
    assert!(buffer.read_bytes(1, &mut output, false));
    assert_eq!(output, [1, 2, 3, 4]);
    buffer.begin_frame(true);
    assert_eq!(buffer.num(), 0);
    assert_eq!(buffer.prev_num(), 2);
    assert!(buffer.read_bytes(1, &mut output, true));
    assert_eq!(output, [1, 2, 3, 4]);
    buffer.begin_frame(false);
    assert_eq!(buffer.num(), 0);
    assert_eq!(buffer.prev_num(), 2);
    assert!(!buffer.read_bytes(1, &mut output, false));
    assert_eq!(output, [0, 0, 0, 0]);
    buffer.reserve(4);
    buffer.reset();
    assert_eq!(buffer.num(), 0);
    assert_eq!(buffer.prev_num(), 0);
    buffer.empty();
    assert!(buffer.get_data().is_empty());
    assert!(buffer.get_prev_data().is_empty());
    Ok(())
}

/// Run all Niagara data interface checks.
pub fn run() -> Result<(), String> {
    audio_spectrum().map_err(|e| format!("Audio spectrum: {e}"))?;
    audio_oscilloscope().map_err(|e| format!("Audio oscilloscope: {e}"))?;
    simple_counter().map_err(|e| format!("Simple counter: {e}"))?;
    system_properties().map_err(|e| format!("System properties: {e}"))?;
    emitter_properties().map_err(|e| format!("Emitter properties: {e}"))?;
    neighbor_grid3d().map_err(|e| format!("Neighbor grid 3D: {e}"))?;
    mesh_common().map_err(|e| format!("Mesh common: {e}"))?;
    resource_array_writer().map_err(|e| format!("Resource array writer: {e}"))?;
    simplex_noise().map_err(|e| format!("Simplex noise: {e}"))?;
    curl_noise().map_err(|e| format!("Curl noise: {e}"))?;
    color_curve().map_err(|e| format!("Color curve: {e}"))?;
    grid_2d_collection().map_err(|e| format!("Grid 2D: {e}"))?;
    grid_3d_collection().map_err(|e| format!("Grid 3D: {e}"))?;
    static_mesh().map_err(|e| format!("Static mesh: {e}"))?;
    skeletal_mesh().map_err(|e| format!("Skeletal mesh: {e}"))?;
    simulation_stage().map_err(|e| format!("Simulation stage: {e}"))?;
    deferred_method_queue().map_err(|e| format!("Deferred method queue: {e}"))?;
    data_channel_variable_buffer().map_err(|e| format!("Data channel variable buffer: {e}"))?;
    array_data_interfaces().map_err(|e| format!("Array data interfaces: {e}"))?;
    graph_cache_and_tick_behavior()
        .map_err(|e| format!("Niagara graph cache and tick behavior: {e}"))?;
    array_niagara_id().map_err(|e| format!("Niagara ID array: {e}"))?;
    system_static_buffers().map_err(|e| format!("Niagara static buffers: {e}"))?;
    data_manager().map_err(|e| format!("Niagara data manager: {e}"))?;
    niagara_events().map_err(|e| format!("Niagara events: {e}"))?;
    data_channel_variable().map_err(|e| format!("Niagara data channel variable: {e}"))?;
    data_channel_requests().map_err(|e| format!("Niagara data channel requests: {e}"))?;
    script_runtime_cooked_data().map_err(|e| format!("Niagara script runtime cooked data: {e}"))?;
    curve_base().map_err(|e| format!("Niagara curve base: {e}"))?;
    solo_reason_and_message_store()
        .map_err(|e| format!("Niagara solo reason and message store: {e}"))?;
    validation_and_analytics().map_err(|e| format!("Niagara validation and analytics: {e}"))?;
    stateless_noise_lut().map_err(|e| format!("Niagara stateless noise LUT: {e}"))?;
    vector_curves().map_err(|e| format!("Niagara vector curves: {e}"))?;
    Ok(())
}
