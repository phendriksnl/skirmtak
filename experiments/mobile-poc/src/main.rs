use mobile_poc::*;

fn main() {
    let qr = parse_koppel_uri("skirmtak://koppel?server=beta.pewpatrol.nl&code=DEMO&kant=Blauw")
        .expect("QR");
    let KoppelInfo::Veld { host, kant, .. } = qr else {
        return;
    };
    println!("QR gelezen: host={host} kant={kant}");

    let mut st = FieldState::new("viper", &kant, "Team Lead");
    st.battery_pct = 88;
    println!(
        "Aanbevolen GPS-interval (bewegend): {} s",
        st.recommended_gps_interval_s(true)
    );

    let cot = build_cot_position(
        "skirm-viper",
        &st.callsign,
        &st.team,
        &st.role,
        52.52905,
        5.52870,
        st.status,
        "2026-12-22T08:00:00Z",
    )
    .unwrap();
    let now = cot.time;
    st.enqueue(cot);
    st.transport = Transport::LoRa;
    println!(
        "Simulatie: gereed voor transport, nog niet bevestigd: {:?}",
        st.pending(now)
    );

    let mut sos = SosHoldGuard::new(1500);
    sos.press(0);
    println!("SOS na 750 ms: {:?}", sos.poll(750));
    println!("SOS na 1500 ms: {:?}", sos.poll(1500));
}
