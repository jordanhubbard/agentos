#define _GNU_SOURCE
#include <sys/mman.h>
#include <sys/wait.h>
#include <assert.h>
#include <errno.h>
#include <unistd.h>
#include <fcntl.h>
#include <stdio.h>
int main(void){
    int fd=memfd_create("temporary-seal-probe",MFD_CLOEXEC|MFD_ALLOW_SEALING);
    assert(fd>=0 && !ftruncate(fd,2LL<<30));
    assert(!fcntl(fd,F_ADD_SEALS,F_SEAL_GROW|F_SEAL_SHRINK));
    void *p=mmap(0,4096,PROT_READ|PROT_WRITE,MAP_SHARED,fd,0);
    assert(p!=MAP_FAILED);
    int syncfd[2];
    assert(!pipe(syncfd));
    pid_t child=fork();
    assert(child>=0);
    if(!child){
        close(syncfd[1]);
        close(fd);
        char c;
        _exit(read(syncfd[0],&c,1)==0?0:1);
    }
    close(syncfd[0]);
    assert(!munmap(p,4096));
    assert(fcntl(fd,F_ADD_SEALS,F_SEAL_WRITE|F_SEAL_SEAL)==-1 && errno==EBUSY);
    puts("parent unmapped, forked mapping remains: EBUSY");
    close(syncfd[1]);
    int status;
    assert(waitpid(child,&status,0)==child && !status);
    assert(!fcntl(fd,F_ADD_SEALS,F_SEAL_WRITE|F_SEAL_SEAL));
    puts("child reaped: sealed");
}
