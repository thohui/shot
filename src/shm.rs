use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use memmap2::MmapMut;
use wayrs_client::Connection;
use wayrs_client::protocol::{WlBuffer, WlShm, WlShmPool, wl_shm};

/// Layout of a pixel buffer.
#[derive(Clone, Copy)]
pub struct BufferInfo {
    pub format: wl_shm::Format,
    pub width: u32,
    pub height: u32,
    pub stride: u32, // bytes per row, may include padding
}

impl BufferInfo {
    pub fn size(&self) -> usize {
        (self.stride * self.height) as usize
    }
}

pub struct ShmBuffers {
    memory: MmapMut,
    pool: WlShmPool,
    buffers: Vec<WlBuffer>,
    busy: Arc<[AtomicBool]>, // compositor is still reading buffer i
    size: usize,
}

impl ShmBuffers {
    pub fn new<D>(
        conn: &mut Connection<D>,
        shm: WlShm,
        info: BufferInfo,
        count: usize,
    ) -> Result<Self, Box<dyn Error>> {
        let size = info.size();
        let fd = rustix::fs::memfd_create("shot", rustix::fs::MemfdFlags::CLOEXEC)?;
        rustix::fs::ftruncate(&fd, (size * count) as u64)?;
        let memory = unsafe { MmapMut::map_mut(&fd)? };
        let pool = shm.create_pool(conn, fd, (size * count) as i32);

        let busy: Arc<[AtomicBool]> = (0..count).map(|_| AtomicBool::new(false)).collect();
        let buffers = (0..count)
            .map(|i| {
                let busy = busy.clone();
                pool.create_buffer_with_cb(
                    conn,
                    (i * size) as i32,
                    info.width as i32,
                    info.height as i32,
                    info.stride as i32,
                    info.format,
                    // the only buffer event: the compositor is done reading it
                    move |_| busy[i].store(false, Ordering::Relaxed),
                )
            })
            .collect();

        Ok(Self {
            memory,
            pool,
            buffers,
            busy,
            size,
        })
    }

    /// Get a buffer from the pool.
    pub fn next_free(&mut self) -> Option<(WlBuffer, &mut [u8])> {
        let i = self.busy.iter().position(|b| !b.load(Ordering::Relaxed))?;
        self.busy[i].store(true, Ordering::Relaxed);
        Some((
            self.buffers[i],
            &mut self.memory[i * self.size..][..self.size],
        ))
    }

    /// Destroy the buffers and the pool.
    pub fn destroy<D>(self, conn: &mut Connection<D>) {
        for buffer in self.buffers {
            buffer.destroy(conn);
        }
        self.pool.destroy(conn);
    }
}
