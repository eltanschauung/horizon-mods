fn centre(plan: &Plan) -> std::ops::ControlFlow<Vec3> {
    if plan.dim.id() == crate::game::gensokyo_portal::ID {
        let p = plan.approximate;
        return std::ops::ControlFlow::Break(Vec3::new(
            p.x as f64 + 0.5,
            p.y as f64,
            p.z as f64 + 0.5,
        ));
    }
    std::ops::ControlFlow::Continue(())
}
