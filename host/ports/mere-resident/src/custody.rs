pub fn grant(
    grants: &djinn::door::app_admission::AppRouteGrants,
) -> Result<(), ostiary::route::ResidentEndpointRouteError> {
    let route = ostiary::route::ResidentEndpointRoute::new(
        castellan_client::custody::CUSTODY_ROUTE,
        std::time::Duration::from_millis(50),
    )?;
    grants.update(|routes| routes.serve(route));
    Ok(())
}
