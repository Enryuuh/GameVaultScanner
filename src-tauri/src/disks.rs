//! Unidades del sistema.

use std::sync::mpsc;
use std::time::Duration;

use windows::core::HSTRING;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    QueryDosDeviceW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Ioctl::VOLUME_DISK_EXTENTS;
use windows::Win32::System::IO::DeviceIoControl;

use crate::types::{DiskInfo, DriveType};

/// `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS`: los metadatos de `windows` no la incluyen.
const GET_VOLUME_DISK_EXTENTS: u32 = 0x0056_0000;

/// Una unidad de red caida puede bloquear la consulta decenas de segundos.
const DRIVE_TIMEOUT: Duration = Duration::from_secs(3);

pub fn list() -> Vec<DiskInfo> {
    let mask = unsafe { GetLogicalDrives() };
    let pending: Vec<_> = (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || tx.send(read((b'A' + i) as char)));
            rx
        })
        .collect();

    pending.into_iter().filter_map(|rx| rx.recv_timeout(DRIVE_TIMEOUT).ok().flatten()).collect()
}

fn read(letter: char) -> Option<DiskInfo> {
    let drive = format!("{letter}:");
    let root = HSTRING::from(format!("{drive}\\"));

    // Valores documentados de GetDriveType.
    let reported = match unsafe { GetDriveTypeW(&root) } {
        2 => DriveType::Removable,
        3 => DriveType::Fixed,
        4 => DriveType::Network,
        5 => return None, // optica
        _ => DriveType::Other,
    };

    let (mut total, mut free) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)) }.ok()?;
    if total == 0 {
        return None;
    }

    let mut label = [0u16; 261];
    let label = unsafe { GetVolumeInformationW(&root, Some(&mut label), None, None, None, None) }
        .map(|_| String::from_utf16_lossy(&label).trim_end_matches('\0').to_string())
        .unwrap_or_default();

    let drive_type = match reported {
        DriveType::Fixed if !is_real_volume(&device_of(&drive)) => DriveType::Virtual,
        other => other,
    };
    Some(DiskInfo {
        physical_disk: if drive_type == DriveType::Fixed { physical_disk(&drive) } else { None },
        drive,
        label,
        total_bytes: total,
        used_bytes: total.saturating_sub(free),
        free_bytes: free,
        drive_type,
    })
}

/// Dispositivo del sistema al que apunta una letra.
fn device_of(drive: &str) -> String {
    let mut target = [0u16; 1024];
    let len = unsafe { QueryDosDeviceW(&HSTRING::from(drive), Some(&mut target)) } as usize;
    // Devuelve una lista separada por nulos; la primera es la vigente.
    target[..len].split(|c| *c == 0).next().map(String::from_utf16_lossy).unwrap_or_default()
}

/// Google Drive se anuncia como disco fijo y una letra creada con `subst` repite otra
/// unidad. Solo las particiones de verdad cuelgan de `HarddiskVolume`.
fn is_real_volume(device: &str) -> bool {
    device.starts_with(r"\Device\HarddiskVolume")
}

/// Numero de disco fisico, o `None` si el volumen abarca varios o no se puede saber.
fn physical_disk(drive: &str) -> Option<u32> {
    let device = HSTRING::from(format!(r"\\.\{drive}"));
    // Acceso 0: basta para consultar y no requiere administrador.
    let handle = unsafe {
        CreateFileW(
            &device,
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .ok()?;

    let mut extents = VOLUME_DISK_EXTENTS::default();
    let mut returned = 0u32;
    let result = unsafe {
        DeviceIoControl(
            handle,
            GET_VOLUME_DISK_EXTENTS,
            None,
            0,
            Some(&mut extents as *mut _ as *mut _),
            size_of::<VOLUME_DISK_EXTENTS>() as u32,
            Some(&mut returned),
            None,
        )
    };
    let _ = unsafe { CloseHandle(handle) };

    // Con varios discos la llamada falla por falta de espacio en `extents`.
    result.ok()?;
    (extents.NumberOfDiskExtents == 1).then(|| extents.Extents[0].DiskNumber)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_las_particiones_son_discos_reales() {
        assert!(is_real_volume(r"\Device\HarddiskVolume3"));
        assert!(!is_real_volume(r"\Device\Volume{d6cc17c5-1734-4085-bce7-964f1e9f5de9}"));
        assert!(!is_real_volume(r"\??\D:\Juegos"));
        assert!(!is_real_volume(""));
    }

    #[test]
    fn el_disco_del_sistema_existe_y_cuadra() {
        let system = std::env::var("SystemDrive").unwrap();
        let disks = list();
        let d = disks.iter().find(|d| d.drive == system).expect("falta el disco del sistema");
        assert_eq!(d.drive_type, DriveType::Fixed);
        assert_eq!(d.used_bytes + d.free_bytes, d.total_bytes);
    }
}
