use chaos::{
    FAABB3, FAABBTree, FAABBTreeConfig, FBVHParticles, FImplicitBox3, FImplicitSphere3,
    TBoundingVolumeHierarchy,
};

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Sort collected payload indices into ascending order.
fn sorted(mut values: Vec<usize>) -> Vec<usize> {
    values.sort_unstable();
    values
}

/// Verify AABB growth, overlap, signed distance and ray intersection.
fn aabb_basics() -> Result<(), String> {
    let bounds = FAABB3::new([-1., -2., -3.], [1., 2., 3.]);
    assert_eq!(bounds.center(), [0., 0., 0.]);
    assert_eq!(bounds.extents(), [2., 4., 6.]);
    assert_eq!(bounds.largest_axis(), 2);
    assert!(close(bounds.area(), 88., 1e-12));
    assert!(close(bounds.volume(), 48., 1e-12));
    assert!(bounds.contains_point([1., 2., 3.]));
    assert!(!bounds.contains_point([1.01, 0., 0.]));
    assert!(bounds.intersects(&FAABB3::new([0., 0., 0.], [4., 4., 4.])));
    assert!(!bounds.intersects(&FAABB3::new([2., 0., 0.], [3., 1., 1.])));
    let shared = bounds
        .intersection(&FAABB3::new([0., 0., 0.], [4., 4., 4.]))
        .ok_or("Missing AABB intersection")?;
    assert_eq!(shared, FAABB3::new([0., 0., 0.], [1., 2., 3.]));
    assert!(bounds.contains(&shared));
    assert_eq!(
        bounds.union(&FAABB3::new([2., 2., 2.], [3., 3., 3.])).max,
        [3., 3., 3.]
    );

    let mut grown = FAABB3::empty();
    assert!(grown.is_empty());
    assert!(!grown.is_valid());
    grown.grow_to_include_point([1., 2., 3.]);
    assert_eq!(grown.min, [1., 2., 3.]);
    grown.grow_to_include(&bounds);
    assert_eq!(grown, bounds);
    let mut thickened = bounds;
    thickened.thicken(1.);
    assert_eq!(thickened.min, [-2., -3., -4.]);
    assert_eq!(thickened.max, [2., 3., 4.]);
    let mut shrunk = bounds;
    shrunk.shrink_symmetrically([0.5; 3]);
    assert_eq!(shrunk.min, [-0.5, -1.5, -2.5]);
    let moved = bounds.support([-1., 0., 0.]);
    assert_eq!(moved, [-1., 2., 3.]);
    let points = bounds.sample_points();
    assert_eq!(points[0], [-1., -2., -3.]);
    assert_eq!(points[7], [1., 2., 3.]);
    assert_eq!(FAABB3::from_points(&points), bounds);

    assert!(close(bounds.signed_distance([0., 0., 0.]), -1., 1e-12));
    let (outside_distance, outside_normal) = bounds.phi_with_normal([3., 4., 0.]);
    assert!(close(outside_distance, 8_f64.sqrt(), 1e-12));
    assert!(close(
        outside_normal[0],
        std::f64::consts::FRAC_1_SQRT_2,
        1e-12
    ));
    assert!(close(
        outside_normal[1],
        std::f64::consts::FRAC_1_SQRT_2,
        1e-12
    ));
    assert_eq!(bounds.closest_point([3., 4., 0.]), [1., 2., 0.]);

    let hit = bounds
        .raycast([0., 0., 10.], [0., 0., -1.], 20.)
        .ok_or("Ray missed AABB")?;
    assert!(close(hit.entry, 7., 1e-12));
    assert!(close(hit.exit, 13., 1e-12));
    let inside = bounds
        .raycast([0., 0., 0.], [0., 0., 1.], 5.)
        .ok_or("Ray starting inside missed AABB")?;
    assert!(close(inside.entry, 0., 1e-12));
    assert!(close(inside.exit, 3., 1e-12));
    assert!(bounds.raycast([0., 0., 10.], [1., 0., 0.], 10.).is_none());
    assert!(bounds.raycast([0., 0., 10.], [0., 0., 0.], 10.).is_none());

    let inertia = bounds.inertia_tensor(12.);
    assert!(close(inertia[0][0], 52., 1e-12));
    assert!(close(inertia[1][1], 40., 1e-12));
    assert!(close(inertia[2][2], 20., 1e-12));
    assert_eq!(inertia[0][1], 0.);
    Ok(())
}

/// Verify sphere and oriented box distance, support and ray queries.
fn primitives() -> Result<(), String> {
    let sphere = FImplicitSphere3::new([0., 0., 0.], 2.)
        .map_err(|error| format!("Build sphere: {error}"))?;
    assert!(close(sphere.signed_distance([3., 0., 0.]), 1., 1e-12));
    let (distance, normal) = sphere.phi_with_normal([3., 0., 0.]);
    assert!(close(distance, 1., 1e-12));
    assert_eq!(normal, [1., 0., 0.]);
    assert!(sphere.contains([1., 1., 1.]));
    assert!(!sphere.intersects_aabb(&FAABB3::new([2.5, 0., 0.], [3., 3., 3.])));
    assert!(sphere.intersects_aabb(&FAABB3::new([1.5, 0., 0.], [3., 3., 3.])));
    let hit = sphere
        .raycast([-5., 0., 0.], [1., 0., 0.], 10.)
        .ok_or("Ray missed sphere")?;
    assert!(close(hit.entry, 3., 1e-12));
    assert!(close(hit.exit, 7., 1e-12));
    let inside = sphere
        .raycast([0., 0., 0.], [0., 1., 0.], 5.)
        .ok_or("Ray inside sphere missed")?;
    assert!(close(inside.entry, 0., 1e-12));
    assert!(close(inside.exit, 2., 1e-12));
    assert_eq!(sphere.support([2., 0., 0.]), Some([2., 0., 0.]));
    assert!(sphere.support([0., 0., 0.]).is_none());
    assert_eq!(sphere.to_aabb(), FAABB3::new([-2.; 3], [2.; 3]));
    assert!(close(
        sphere.volume(),
        4. / 3. * std::f64::consts::PI * 8.,
        1e-12
    ));

    let cube = FImplicitBox3::axis_aligned([0.; 3], [1., 2., 3.])
        .map_err(|error| format!("Build cube: {error}"))?;
    assert_eq!(cube.vertices()[0], [-1., -2., -3.]);
    assert_eq!(cube.vertices()[7], [1., 2., 3.]);
    assert_eq!(FImplicitBox3::FACES[5], [4, 5, 7, 6]);
    assert_eq!(cube.support([1., 0., 0.]), [1., 2., 3.]);
    assert!(close(cube.signed_distance([0., 0., 0.]), -1., 1e-12));
    let (distance, normal) = cube.phi_with_normal([2., 0., 0.]);
    assert!(close(distance, 1., 1e-12));
    assert_eq!(normal, [1., 0., 0.]);
    assert_eq!(cube.closest_point([5., 0., 0.]), [1., 0., 0.]);
    assert!(cube.contains([1., 2., 3.]));
    assert!(close(cube.volume(), 48., 1e-12));
    assert_eq!(cube.to_aabb(), FAABB3::new([-1., -2., -3.], [1., 2., 3.]));
    let hit = cube
        .raycast([5., 0., 0.], [-1., 0., 0.], 10.)
        .ok_or("Ray missed box")?;
    assert!(close(hit.entry, 4., 1e-12));
    assert!(close(hit.exit, 6., 1e-12));

    let angle = std::f64::consts::FRAC_1_SQRT_2;
    let rotated = FImplicitBox3::new(
        [0.; 3],
        [2., 1., 1.],
        ue_core::transform::FQuat([0., 0., angle, angle]),
    )
    .map_err(|error| format!("Build rotated box: {error}"))?;
    let support = rotated.support([1., 0., 0.]);
    assert!(close(support[0], 1., 1e-12));
    assert!(close(support[1].abs(), 2., 1e-12));
    let hit = rotated
        .raycast([3., 0., 0.], [-1., 0., 0.], 10.)
        .ok_or("Ray missed rotated box")?;
    assert!(close(hit.entry, 2., 1e-12));
    assert!(close(hit.exit, 4., 1e-12));
    let bounds = rotated.to_aabb();
    assert!(close(bounds.min[0], -1., 1e-12));
    assert!(close(bounds.max[1], 2., 1e-12));
    assert!(
        FImplicitBox3::new(
            [0.; 3],
            [-1., 1., 1.],
            ue_core::transform::FQuat([0., 0., 0., 1.])
        )
        .is_err()
    );
    Ok(())
}

/// Exercise dynamic insertion, update, removal, queries and validation.
fn tree_dynamic() -> Result<(), String> {
    let mut tree = FAABBTree::dynamic().map_err(|error| format!("Build dynamic tree: {error}"))?;
    let one = FAABB3::new([0., 0., 0.], [1., 1., 1.]);
    let two = FAABB3::new([5., 0., 0.], [6., 1., 1.]);
    let three = FAABB3::new([1., 1., 1.], [1., 1., 1.]);
    let four = FAABB3::new([10., 0., 0.], [11., 1., 1.]);
    tree.insert(1, one)
        .map_err(|error| format!("Insert first box: {error}"))?;
    tree.insert(2, two)
        .map_err(|error| format!("Insert second box: {error}"))?;
    assert!(tree.insert(1, one).is_err());
    tree.insert(3, three)
        .map_err(|error| format!("Insert zero box: {error}"))?;
    tree.insert(4, four)
        .map_err(|error| format!("Insert fourth box: {error}"))?;
    assert_eq!(tree.len(), 4);
    assert!(!tree.is_empty());
    assert!(tree.contains(&2));
    let stats = tree
        .validate()
        .map_err(|error| format!("Validate tree: {error}"))?;
    assert_eq!(stats.payloads, 4);
    assert_eq!(stats.dirty_elements, 0);
    assert!(stats.leaves >= 1);
    assert!(stats.depth >= 2);

    let mut overlaps = Vec::new();
    let query = FAABB3::new([0.5, 0., 0.], [2., 0.5, 0.5]);
    tree.overlap(&query, |payload, _| {
        overlaps.push(payload);
        true
    });
    assert_eq!(sorted(overlaps), vec![1]);

    let mut rays = Vec::new();
    tree.raycast([-5., 0.5, 0.5], [1., 0., 0.], 20., |payload, _, entry| {
        rays.push((payload, entry));
        true
    });
    rays.sort_by(|left, right| left.1.total_cmp(&right.1));
    assert_eq!(
        rays.iter().map(|(payload, _)| *payload).collect::<Vec<_>>(),
        vec![1, 2, 4]
    );
    assert!(close(rays[0].1, 5., 1e-12));
    assert!(close(rays[1].1, 10., 1e-12));
    assert!(close(rays[2].1, 15., 1e-12));

    let mut swept = Vec::new();
    tree.sweep(
        [-5., 1.5, 0.5],
        [1., 0., 0.],
        [0.5, 0.5, 0.5],
        20.,
        |payload, _, _| {
            swept.push(payload);
            true
        },
    );
    assert_eq!(sorted(swept), vec![1, 2, 3, 4]);
    let mut stopped = 0;
    let visited = tree.overlap(&FAABB3::new([-10.; 3], [20.; 3]), |_, _| {
        stopped += 1;
        stopped < 2
    });
    assert_eq!(visited, 1);

    let moved = FAABB3::new([20., 0., 0.], [21., 1., 1.]);
    assert!(
        tree.update(2, moved)
            .map_err(|error| format!("Update box: {error}"))?
    );
    assert_eq!(tree.get_bounds(&2), Some(moved));
    let mut old = Vec::new();
    tree.overlap(&FAABB3::new([4.5, 0., 0.], [6.5, 1., 1.]), |payload, _| {
        old.push(payload);
        true
    });
    assert!(old.is_empty());
    let mut new = Vec::new();
    tree.overlap(&moved, |payload, _| {
        new.push(payload);
        true
    });
    assert_eq!(new, vec![2]);
    assert!(
        !tree
            .update(99, moved)
            .map_err(|error| format!("Update missing box: {error}"))?
    );
    assert!(tree.contains(&99));
    assert!(tree.remove(&99));
    assert!(tree.update(2, FAABB3::empty()).is_err());
    assert!(tree.remove(&2));
    assert!(!tree.remove(&2));
    tree.validate()
        .map_err(|error| format!("Validate after removal: {error}"))?;
    assert!(tree.remove(&1));
    assert!(tree.remove(&3));
    assert!(tree.remove(&4));
    assert!(tree.is_empty());
    assert_eq!(
        tree.validate()
            .map_err(|error| format!("Validate empty tree: {error}"))?
            .nodes,
        0
    );
    assert!(tree.root_bounds().is_none());
    assert!(tree.get_bounds(&1).is_none());

    let mut padded = FAABBTree::with_config(FAABBTreeConfig::dynamic())
        .map_err(|error| format!("Build padded tree: {error}"))?;
    padded
        .insert(7, one)
        .map_err(|error| format!("Insert padded box: {error}"))?;
    assert_eq!(padded.get_bounds(&7), Some(one));
    let moved_bounds = FAABB3::new([2., 0., 0.], [3., 1., 1.]);
    assert!(
        padded
            .update(7, moved_bounds)
            .map_err(|error| format!("Update padded box: {error}"))?
    );
    assert_eq!(padded.get_bounds(&7), Some(moved_bounds));
    padded
        .validate()
        .map_err(|error| format!("Validate padded tree: {error}"))?;
    assert!(
        FAABBTree::with_config(FAABBTreeConfig {
            max_payload_bounds: -1.,
            ..FAABBTreeConfig::default()
        })
        .is_err()
    );
    Ok(())
}

/// Deterministic linear congruential generator for randomized query coverage.
struct Lcg {
    state: u64,
}

impl Lcg {
    /// Seed a deterministic generator sequence.
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Advance the generator and return a new value.
    fn next(&mut self) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.state >> 11
    }

    /// Produce a uniform value in the closed unit interval.
    fn unit(&mut self) -> f64 {
        (self.next() % 1_000_001) as f64 / 1_000_000.
    }

    /// Produce a uniform value between two bounds.
    fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    /// Produce a random AABB around a center with non-negative extents.
    fn bounds(&mut self, center_range: f64, extent_range: f64) -> FAABB3 {
        let center: [f64; 3] = std::array::from_fn(|_| self.range(-center_range, center_range));
        let half: [f64; 3] = std::array::from_fn(|_| self.range(0.5, extent_range));
        FAABB3::new(
            std::array::from_fn(|axis| center[axis] - half[axis]),
            std::array::from_fn(|axis| center[axis] + half[axis]),
        )
    }
}

/// Compare tree queries against brute force over deterministic random boxes.
fn tree_queries_match_bruteforce() -> Result<(), String> {
    let mut rng = Lcg::new(0x5eed_1234);
    let mut items: Vec<(usize, FAABB3)> = (0..120).map(|id| (id, rng.bounds(50., 5.))).collect();
    let mut tree = FAABBTree::build_dynamic(items.iter().copied())
        .map_err(|error| format!("Build tree: {error}"))?;
    tree.validate()
        .map_err(|error| format!("Validate built tree: {error}"))?;
    for query_index in 0..25 {
        let query = rng.bounds(50., 10.);
        let expected: Vec<usize> = items
            .iter()
            .filter(|(_, bounds)| bounds.intersects(&query))
            .map(|(id, _)| *id)
            .collect();
        let mut actual = Vec::new();
        tree.overlap(&query, |payload, _| {
            actual.push(payload);
            true
        });
        assert_eq!(sorted(actual), expected, "overlap query {query_index}");

        let y = rng.range(-55., 55.);
        let z = rng.range(-55., 55.);
        let expected_ray: Vec<usize> = items
            .iter()
            .filter(|(_, bounds)| bounds.raycast([-100., y, z], [1., 0., 0.], 200.).is_some())
            .map(|(id, _)| *id)
            .collect();
        let mut actual_ray = Vec::new();
        tree.raycast([-100., y, z], [1., 0., 0.], 200., |payload, _, _| {
            actual_ray.push(payload);
            true
        });
        assert_eq!(sorted(actual_ray), expected_ray, "ray query {query_index}");

        let extent = [0.5, 1., 2.];
        let expected_sweep: Vec<usize> = items
            .iter()
            .filter(|(_, bounds)| {
                let mut expanded = *bounds;
                expanded.grow_by_vector(extent);
                expanded
                    .raycast([-100., y, z], [1., 0., 0.], 200.)
                    .is_some()
            })
            .map(|(id, _)| *id)
            .collect();
        let mut actual_sweep = Vec::new();
        tree.sweep(
            [-100., y, z],
            [1., 0., 0.],
            extent,
            200.,
            |payload, _, _| {
                actual_sweep.push(payload);
                true
            },
        );
        assert_eq!(
            sorted(actual_sweep),
            expected_sweep,
            "sweep query {query_index}"
        );
    }
    for id in (0..items.len()).step_by(3) {
        let moved = rng.bounds(50., 5.);
        items[id].1 = moved;
        tree.update(id, moved)
            .map_err(|error| format!("Update random box: {error}"))?;
    }
    let stats = tree
        .validate()
        .map_err(|error| format!("Validate moved tree: {error}"))?;
    assert_eq!(stats.nodes, 2 * stats.leaves - 1);
    assert!(stats.depth < 40);
    for &id in &[0_usize, 5, 30, 95, 119] {
        let query = items[id].1;
        let mut found = Vec::new();
        tree.overlap(&query, |payload, _| {
            found.push(payload);
            true
        });
        assert!(found.contains(&id));
        let expected: Vec<usize> = items
            .iter()
            .filter(|(_, bounds)| bounds.intersects(&query))
            .map(|(other, _)| *other)
            .collect();
        assert_eq!(sorted(found), expected);
    }
    for id in (0..items.len()).step_by(5) {
        assert!(tree.remove(&id));
    }
    let remaining: Vec<usize> = items
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| id % 5 != 0)
        .collect();
    let stats = tree
        .validate()
        .map_err(|error| format!("Validate pruned tree: {error}"))?;
    assert_eq!(stats.payloads, remaining.len());
    tree.clear();
    assert!(tree.is_empty());
    assert_eq!(tree.overlap(&FAABB3::full(), |_, _| true), 0);
    Ok(())
}

/// Verify hierarchy queries against brute force and rebuild behavior.
fn hierarchy_queries() -> Result<(), String> {
    let mut bounds = Vec::new();
    for x in 0..10 {
        for y in 0..10 {
            let center = [x as f64 * 4., y as f64 * 4., 0.];
            bounds.push(FAABB3::new(
                [center[0] - 1., center[1] - 1., -1.],
                [center[0] + 1., center[1] + 1., 1.],
            ));
        }
    }
    let mut hierarchy = TBoundingVolumeHierarchy::build(&bounds, 6)
        .map_err(|error| format!("Build hierarchy: {error}"))?;
    assert!(hierarchy.node_count() > 0);
    assert!(hierarchy.leaf_count() > 0);
    assert_eq!(hierarchy.max_levels(), 6);
    let root = hierarchy.bounds().ok_or("Missing hierarchy bounds")?;
    assert_eq!(root.min, [-1., -1., -1.]);
    assert_eq!(root.max, [37., 37., 1.]);

    let query = FAABB3::new([7., 7., 0.], [8., 8., 0.]);
    assert_eq!(hierarchy.find_all_intersections_box(&query), vec![22]);
    assert_eq!(
        hierarchy.find_all_intersections_point([8., 8., 0.]),
        vec![22]
    );
    assert!(
        hierarchy
            .find_all_intersections_point([6., 6., 0.])
            .is_empty()
    );
    let mut visited = Vec::new();
    assert_eq!(
        hierarchy.visit_all_intersections(&query, |index| visited.push(index)),
        1
    );
    assert_eq!(visited, vec![22]);

    let broad = FAABB3::new([-10., -10., -1.], [10., 10., 1.]);
    let expected: Vec<usize> = bounds
        .iter()
        .enumerate()
        .filter(|(_, bounds)| bounds.intersects(&broad))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(hierarchy.find_all_intersections_box(&broad), expected);

    let ray_start = [-5., 8., 0.];
    let ray_length = 50.;
    let expected_ray: Vec<usize> = bounds
        .iter()
        .enumerate()
        .filter(|(_, bounds)| {
            bounds
                .raycast(ray_start, [1., 0., 0.], ray_length)
                .is_some()
        })
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        hierarchy.find_all_intersections_ray(ray_start, [1., 0., 0.], ray_length),
        expected_ray
    );
    assert_eq!(expected_ray, vec![2, 12, 22, 32, 42, 52, 62, 72, 82, 92]);
    assert!(
        hierarchy
            .find_all_intersections_ray(ray_start, [0., 0., 0.], ray_length)
            .is_empty()
    );
    assert!(
        hierarchy
            .find_all_intersections_ray(ray_start, [1., 0., 0.], -1.)
            .is_empty()
    );
    assert!(
        hierarchy
            .find_all_intersections_box(&FAABB3::empty())
            .is_empty()
    );

    let moved = FAABB3::new([100., 100., 0.], [101., 101., 1.]);
    let previous = bounds[22];
    bounds[22] = moved;
    hierarchy
        .update_hierarchy(&bounds)
        .map_err(|error| format!("Update hierarchy: {error}"))?;
    assert!(hierarchy.find_all_intersections_box(&previous).is_empty());
    assert_eq!(
        hierarchy.find_all_intersections_point([100.5, 100.5, 0.5]),
        vec![22]
    );

    assert_eq!(TBoundingVolumeHierarchy::with_max_levels(0).max_levels(), 0);
    let invalid = FAABB3::new([1., 0., 0.], [0., 0., 0.]);
    let invalid_hierarchy = TBoundingVolumeHierarchy::build(&[invalid], 4)
        .map_err(|error| format!("Build invalid hierarchy: {error}"))?;
    assert_eq!(invalid_hierarchy.global_objects(), &[0]);
    assert_eq!(
        invalid_hierarchy.find_all_intersections_point([0.5, 0., 0.]),
        vec![0]
    );
    let narrow = TBoundingVolumeHierarchy::build(&bounds, 1)
        .map_err(|error| format!("Build shallow hierarchy: {error}"))?;
    assert_eq!(narrow.leaf_count(), 2);
    let empty = TBoundingVolumeHierarchy::build(&[], 4)
        .map_err(|error| format!("Build empty hierarchy: {error}"))?;
    assert!(empty.bounds().is_none());
    assert!(empty.find_all_intersections_box(&broad).is_empty());
    Ok(())
}

/// Exercise particle bounds, thickness, updates and hierarchy rebuilds.
fn particle_queries() -> Result<(), String> {
    let mut particles = FBVHParticles::new();
    assert!(particles.is_empty());
    particles
        .add_particle([0., 0., 0.])
        .map_err(|error| format!("Add particle: {error}"))?;
    particles
        .add_particle([5., 0., 0.])
        .map_err(|error| format!("Add particle: {error}"))?;
    particles
        .add_particle([10., 2., 0.])
        .map_err(|error| format!("Add particle: {error}"))?;
    particles
        .set_thickness(0.25)
        .map_err(|error| format!("Set thickness: {error}"))?;
    assert_eq!(particles.size(), 3);
    assert_eq!(particles.get_x(1), Some([5., 0., 0.]));
    assert_eq!(particles.get_x(3), None);
    assert_eq!(particles.points().len(), 3);
    particles
        .update_acceleration_structures()
        .map_err(|error| format!("Update particles: {error}"))?;
    let query = FAABB3::new([4.6, 0., 0.], [5.4, 0., 0.]);
    assert_eq!(particles.find_all_intersections(&query), vec![1]);
    let gap = FAABB3::new([0.3, 0., 0.], [0.4, 0., 0.]);
    assert!(particles.find_all_intersections(&gap).is_empty());

    particles
        .set_thickness(0.5)
        .map_err(|error| format!("Set thickness: {error}"))?;
    particles
        .update_acceleration_structures()
        .map_err(|error| format!("Update particles: {error}"))?;
    assert_eq!(particles.find_all_intersections(&gap), vec![0]);
    assert_eq!(
        particles.find_all_intersections_point([10.2, 2., 0.]),
        vec![2]
    );
    assert_eq!(
        particles.find_all_intersections_ray([-1., 0., 0.], [1., 0., 0.], 8.),
        vec![0, 1]
    );
    assert!(particles.bounds().is_some());
    assert!(particles.bvh().node_count() > 0);

    particles
        .set_x(1, [1., 0., 0.])
        .map_err(|error| format!("Move particle: {error}"))?;
    particles
        .update_acceleration_structures()
        .map_err(|error| format!("Update particles: {error}"))?;
    assert_eq!(
        particles.find_all_intersections(&query),
        Vec::<usize>::new()
    );
    assert_eq!(
        particles.find_all_intersections_point([1.2, 0., 0.]),
        vec![1]
    );

    assert!(particles.add_particle([f64::NAN, 0., 0.]).is_err());
    assert!(particles.set_x(9, [0., 0., 0.]).is_err());
    assert!(particles.set_thickness(-1.).is_err());
    assert!(particles.set_x(0, [f64::INFINITY, 0., 0.]).is_err());

    particles.clear();
    assert!(particles.is_empty());
    assert!(particles.bounds().is_none());
    let mut custom =
        FBVHParticles::with_max_levels(3).map_err(|error| format!("Particle depth: {error}"))?;
    assert!(custom.add_particle([1., 2., 3.]).is_ok());
    custom
        .update_acceleration_structures()
        .map_err(|error| format!("Update custom particles: {error}"))?;
    assert_eq!(custom.bvh().max_levels(), 3);
    assert!(FBVHParticles::with_max_levels(0).is_ok());
    Ok(())
}

/// Verify static build, dirty-element updates and explicit reoptimization.
fn static_tree_updates() -> Result<(), String> {
    let items: Vec<(usize, FAABB3)> = (0..24)
        .map(|id| {
            let x = (id % 6) as f64 * 3.;
            let y = (id / 6) as f64 * 3.;
            (id, FAABB3::new([x, y, 0.], [x + 1., y + 1., 1.]))
        })
        .collect();
    let mut tree = FAABBTree::build(items.iter().copied())
        .map_err(|error| format!("Build static tree: {error}"))?;
    let stats = tree
        .validate()
        .map_err(|error| format!("Validate static tree: {error}"))?;
    assert_eq!(stats.payloads, 24);
    assert_eq!(stats.dirty_elements, 0);
    assert!(stats.leaves >= 1);
    let old_query = FAABB3::new([2.5, 0., 0.], [3.5, 1., 1.]);
    let mut hits = Vec::new();
    tree.overlap(&old_query, |payload, _| {
        hits.push(payload);
        true
    });
    assert_eq!(hits, vec![1]);
    let moved = FAABB3::new([100., 0., 0.], [101., 1., 1.]);
    assert!(
        tree.update(1, moved)
            .map_err(|error| format!("Update static box: {error}"))?
    );
    assert_eq!(tree.get_bounds(&1), Some(moved));
    let stats = tree
        .validate()
        .map_err(|error| format!("Validate dirty static tree: {error}"))?;
    assert_eq!(stats.dirty_elements, 1);
    let mut old_hits = Vec::new();
    tree.overlap(&old_query, |payload, _| {
        old_hits.push(payload);
        true
    });
    assert!(old_hits.is_empty());
    let mut moved_hits = Vec::new();
    tree.overlap(&moved, |payload, _| {
        moved_hits.push(payload);
        true
    });
    assert_eq!(moved_hits, vec![1]);
    assert!(tree.remove(&2));
    tree.reoptimize_tree()
        .map_err(|error| format!("Reoptimize static tree: {error}"))?;
    let stats = tree
        .validate()
        .map_err(|error| format!("Validate rebuilt static tree: {error}"))?;
    assert_eq!(stats.payloads, 23);
    assert_eq!(stats.dirty_elements, 0);
    let mut moved_hits = Vec::new();
    tree.overlap(&moved, |payload, _| {
        moved_hits.push(payload);
        true
    });
    assert_eq!(moved_hits, vec![1]);
    assert!(tree.remove(&1));
    assert_eq!(tree.len(), 22);
    Ok(())
}

/// Run all Chaos broadphase unit checks.
pub fn run() -> Result<(), String> {
    aabb_basics().map_err(|error| format!("AABB basics: {error}"))?;
    primitives().map_err(|error| format!("Primitives: {error}"))?;
    tree_dynamic().map_err(|error| format!("Dynamic tree: {error}"))?;
    static_tree_updates().map_err(|error| format!("Static tree updates: {error}"))?;
    tree_queries_match_bruteforce().map_err(|error| format!("Tree brute force: {error}"))?;
    hierarchy_queries().map_err(|error| format!("Hierarchy queries: {error}"))?;
    particle_queries().map_err(|error| format!("Particle queries: {error}"))?;
    Ok(())
}
