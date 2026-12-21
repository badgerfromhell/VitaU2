use std::error::Error;
use std::fmt;

const ROUTES_CHUNK: u32 = 0x0003_4121;
const ROUTE_HEADER_SIZE: usize = 0x8C;
const ROUTE_POINT_SIZE: usize = 0x38;

#[derive(Debug, Clone)]
pub struct RoutePoint {
    pub position: [f32; 2],
}

#[derive(Debug, Clone)]
pub struct RouteRecord {
    pub district: u32,
    pub route_id: u16,
    pub name: String,
    pub bounds_min: [f32; 2],
    pub bounds_max: [f32; 2],
    pub points: Vec<RoutePoint>,
}

#[derive(Debug, Clone)]
pub struct RouteNetwork {
    pub routes: Vec<RouteRecord>,
}

impl RouteNetwork {
    pub fn total_points(&self) -> usize {
        self.routes.iter().map(|route| route.points.len()).sum()
    }

    pub fn bounds(&self) -> Option<([f32; 2], [f32; 2])> {
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];

        for route in &self.routes {
            for point in &route.points {
                for axis in 0..2 {
                    min[axis] = min[axis].min(point.position[axis]);
                    max[axis] = max[axis].max(point.position[axis]);
                }
            }
        }

        min[0].is_finite().then_some((min, max))
    }
}

#[derive(Debug, Clone)]
pub struct RouteNetworkError(String);

impl fmt::Display for RouteNetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for RouteNetworkError {}

type Result<T> = std::result::Result<T, RouteNetworkError>;

fn err(message: impl Into<String>) -> RouteNetworkError {
    RouteNetworkError(message.into())
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16> {
    let value = data
        .get(offset..offset + 2)
        .ok_or_else(|| err(format!("route read outside data at 0x{offset:X}")))?;
    Ok(u16::from_le_bytes([value[0], value[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32> {
    let value = data
        .get(offset..offset + 4)
        .ok_or_else(|| err(format!("route read outside data at 0x{offset:X}")))?;
    Ok(u32::from_le_bytes([value[0], value[1], value[2], value[3]]))
}

fn read_f32(data: &[u8], offset: usize) -> Result<f32> {
    Ok(f32::from_bits(read_u32(data, offset)?))
}

fn fixed_string(data: &[u8]) -> Result<String> {
    let end = data
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(data.len());
    let value = std::str::from_utf8(&data[..end])
        .map_err(|_| err("route name is not valid ASCII/UTF-8"))?;
    Ok(value.to_string())
}

fn find_routes_payload(data: &[u8]) -> Result<&[u8]> {
    let mut cursor = 0usize;

    while cursor < data.len() {
        let id = read_u32(data, cursor)?;
        let size = read_u32(data, cursor + 4)? as usize;
        let start = cursor
            .checked_add(8)
            .ok_or_else(|| err("route chunk start overflow"))?;
        let end = start
            .checked_add(size)
            .ok_or_else(|| err("route chunk end overflow"))?;

        if end > data.len() {
            return Err(err(format!("route chunk 0x{id:08X} ends outside file")));
        }

        if id == ROUTES_CHUNK {
            return Ok(&data[start..end]);
        }

        cursor = end;
    }

    Err(err("RoutesFreeRoam chunk 0x00034121 is missing"))
}

pub fn parse_route_network(data: &[u8]) -> Result<RouteNetwork> {
    let payload = find_routes_payload(data)?;
    let mut cursor = 0usize;
    let mut routes = Vec::new();

    while cursor < payload.len() {
        let remaining = payload.len() - cursor;
        if remaining < ROUTE_HEADER_SIZE {
            return Err(err(format!(
                "route {} has only 0x{remaining:X} header bytes left",
                routes.len()
            )));
        }

        let district = read_u32(payload, cursor)?;
        let district_copy = read_u32(payload, cursor + 4)?;
        if district != district_copy {
            return Err(err(format!(
                "route {} district copies disagree: {} and {}",
                routes.len(),
                district,
                district_copy
            )));
        }

        let route_id = read_u16(payload, cursor + 0x0A)?;
        let name = fixed_string(&payload[cursor + 0x10..cursor + 0x30])?;
        if name.is_empty() {
            return Err(err(format!("route {} has an empty name", routes.len())));
        }

        let point_count = read_u16(payload, cursor + 0x34)? as usize;
        let point_count_copy = read_u16(payload, cursor + 0x36)? as usize;
        if point_count != point_count_copy {
            return Err(err(format!(
                "route {} point counts disagree: {} and {}",
                routes.len(),
                point_count,
                point_count_copy
            )));
        }

        let record_size = ROUTE_HEADER_SIZE
            .checked_add(
                point_count
                    .checked_mul(ROUTE_POINT_SIZE)
                    .ok_or_else(|| err("route point byte size overflow"))?,
            )
            .ok_or_else(|| err("route record byte size overflow"))?;
        if record_size > remaining {
            return Err(err(format!(
                "route {} needs 0x{record_size:X} bytes but only 0x{remaining:X} remain",
                routes.len()
            )));
        }

        let bounds_min = [
            read_f32(payload, cursor + 0x60)?,
            read_f32(payload, cursor + 0x64)?,
        ];
        let bounds_max = [
            read_f32(payload, cursor + 0x68)?,
            read_f32(payload, cursor + 0x6C)?,
        ];
        let mut points = Vec::with_capacity(point_count);

        for point_index in 0..point_count {
            let offset = cursor + ROUTE_HEADER_SIZE + point_index * ROUTE_POINT_SIZE;
            let position = [read_f32(payload, offset)?, read_f32(payload, offset + 4)?];
            if !position[0].is_finite() || !position[1].is_finite() {
                return Err(err(format!(
                    "route {} point {} has a non-finite position",
                    routes.len(),
                    point_index
                )));
            }

            // The following float-sized field is zero throughout the Free Roam
            // network. Height is deliberately not invented here: this chunk is
            // the planar route layer and must later be paired with road surfaces.
            let planar_z = read_f32(payload, offset + 8)?;
            if planar_z != 0.0 {
                return Err(err(format!(
                    "route {} point {} unexpectedly has Z {}",
                    routes.len(),
                    point_index,
                    planar_z
                )));
            }

            points.push(RoutePoint { position });
        }

        routes.push(RouteRecord {
            district,
            route_id,
            name,
            bounds_min,
            bounds_max,
            points,
        });
        cursor += record_size;
    }

    if routes.is_empty() {
        return Err(err("RoutesFreeRoam contains no route records"));
    }

    Ok(RouteNetwork { routes })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_u16(data: &mut [u8], offset: usize, value: u16) {
        data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn write_u32(data: &mut [u8], offset: usize, value: u32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn write_f32(data: &mut [u8], offset: usize, value: f32) {
        write_u32(data, offset, value.to_bits());
    }

    #[test]
    fn parses_one_exact_record() {
        let payload_size = ROUTE_HEADER_SIZE + 2 * ROUTE_POINT_SIZE;
        let mut data = vec![0u8; 8 + payload_size];
        write_u32(&mut data, 0, ROUTES_CHUNK);
        write_u32(&mut data, 4, payload_size as u32);
        write_u32(&mut data, 8, 11);
        write_u32(&mut data, 12, 11);
        write_u16(&mut data, 18, 101);
        data[24..38].copy_from_slice(b"TrackRoutesA10");
        write_u16(&mut data, 8 + 0x34, 2);
        write_u16(&mut data, 8 + 0x36, 2);
        write_f32(&mut data, 8 + 0x60, -4.0);
        write_f32(&mut data, 8 + 0x64, 8.0);
        write_f32(&mut data, 8 + 0x68, 3.0);
        write_f32(&mut data, 8 + 0x6C, 12.0);
        write_f32(&mut data, 8 + ROUTE_HEADER_SIZE, -1.0);
        write_f32(&mut data, 8 + ROUTE_HEADER_SIZE + 4, 9.0);
        write_f32(&mut data, 8 + ROUTE_HEADER_SIZE + ROUTE_POINT_SIZE, 2.0);
        write_f32(
            &mut data,
            8 + ROUTE_HEADER_SIZE + ROUTE_POINT_SIZE + 4,
            11.0,
        );

        let network = parse_route_network(&data).unwrap();
        assert_eq!(network.routes.len(), 1);
        assert_eq!(network.total_points(), 2);
        assert_eq!(network.routes[0].route_id, 101);
        assert_eq!(network.routes[0].name, "TrackRoutesA10");
        assert_eq!(network.routes[0].points[1].position, [2.0, 11.0]);
        assert_eq!(network.bounds(), Some(([-1.0, 9.0], [2.0, 11.0])));
    }
}
